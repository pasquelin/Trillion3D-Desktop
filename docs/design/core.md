# Design — Le socle : mémoire, types de base, maths, modules et façade du moteur

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (quatrième passe : relecture de conformité, alignement final avec les six autres designs ; cinquième passe, le même jour : les réponses du mainteneur aux questions du §13 sont reportées, DEC-108 à DEC-113, DEC-116 à DEC-118, table en tête du §13 ; les choix marqués `[à mesurer : banc préparatoire …]` attendent les résultats des bancs, dont la demande est versée à `docs/plan/P1-bancs-preparatoires/core.md` ; le design est représenté au mainteneur avec ses mesures, DEC-107 ; le 2026-11-18, ses réponses aux questions 10 à 12 (DEC-129) et la règle DEC-130 sont reportées, table en tête du §13 ; puis, le 2026-11-18, les résultats de `prep-memoire` sont reportés : chaque `[à mesurer : banc préparatoire prep-memoire …]` est tranché par la règle de la demande ou renvoyé à une question, décisions et chiffres au §12, « Résultats de `prep-memoire` », trois questions nées de la mesure au §13, questions 10 à 12 ; les résultats de `prep-maths` l'étaient déjà, §3.11.3 ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur : compositions solo, réseau et serveur dédié, rôles d'un même programme, place de `math.deterministic`, `PlayerId` au socle, options du multijoueur dans la marque de construction ; §3.12 nouvelle, question 13, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : rôles renommés (`local_pair`, `host`, `join`, `server`, `scripted_player`), DEC-147 (`net` pris par défaut, question 13 close), preuve du calcul identique par valeurs figées, passe LT7 neuve ; puis, le même jour, la deuxième relecture de conformité de DEC-136 reprise (démarrage de `local_pair`, refus de l'hôte) ; puis la troisième relecture de conformité de DEC-136 reprise (DEC-168) ; puis la dixième relecture de conformité de DEC-136 reprise (`ModuleName` au socle) ; puis, le 2026-11-18, la **seconde passe d'amendement**, qui reporte ce qui a été tranché depuis la soumission : études du socle et de l'ordonnanceur (DEC-151 à DEC-154, T-CPU-9 à T-CPU-16, T-BUILD-4), toutes les plateformes et tous les matériels (DEC-142, DEC-148), débogage et travail en équipe (DEC-143 à DEC-145), usages hors jeu (DEC-177, DEC-181 à DEC-184), modules des études de P5, P6b et P6d ; §3.13 à §3.15 et §6.7 nouvelles, table en tête du §13) ; 2026-11-18, troisième passe d'amendement : un seul passage vers le repère de la caméra, un seul générateur à compteur, modules de l'interface, des effets, du monde et du code de jeu, contrat de module rechargeable (DEC-185 à DEC-206) ; §3.16 nouvelle, table en tête du §13 ; **2026-11-19, passe de cohérence** (relecture de cohérence des designs soumis) : `HostKind`, `HostProfile`, `HostSet` et `KnownModule` descendus dans `t3dd_base` (deux boucles de dépendances et une dépendance vers une couche plus haute retirées), un seul nom pour l'annuaire, pour les déclarations de réglages et pour l'envoi d'une commande par un système, hôte `server` du module `scene`, `t3dd_settings_macros` au socle, domaine `setting` au singulier, annuaire estimé sur environ 70 modules, « machine de mesure », correction de `tools/crates.tsv` par `core-L0` ; table en tête du §13 ; **2026-11-19, préparation de la validation (DEC-223)** : chaque point qui attend une mesure porte « à trancher par la mesure », avec son défaut, son banc et sa règle ; l'inverse `index_at` de §3.13 corrigé ; questions restantes au mainteneur ; §13, « Préparation de la validation » ; puis, le même jour, les questions 17 et 18 tranchées par DEC-224, toutes deux en (a) ; 2026-11-19, amendement validé par DEC-226 : chaque lot qui crée une crate inscrit sa ligne dans `tools/crates.tsv` (§14 : L0, L4, L5, L6, L8) ; **2026-11-20, amendement 3, validé avec DEC-228** : deux horloges, `MonotonicClock` sur `std::time::Instant` pour tout instant comparé ou trié entre fils, `ThreadStopwatch` sur `quanta` pour une durée mesurée sur un même fil ; Q-D1 revue ; le journal prend ses instants de `MonotonicClock` (§3.3, §3.5, §3.7, §3.14, §3.16, §4, §8, §10, §11, §12, §13, §14, §15) |
| **Specs d'entrée** | `docs/specs/core.md` (chapeau), `docs/specs/core-memoire-conteneurs.md` ; pour ce que P0 lègue : `docs/specs/modules-et-build.md` ; à connaître : `core-taches-threads.md` (6.9, machine de référence), `core-modele-objet.md` (identités), `pilotage-et-automatisation.md` (journal, codes d'erreur) |
| **Crates concernées** | `t3dd_base`, `t3dd_math`, `t3dd_alloc`, `t3dd_engine` ; nouvelles, demandées ici et acceptées par le mainteneur (§3.1, DEC-108) : `t3dd_collections`, `t3dd_journal` (couche 0), `t3dd_module` (couche 1), `t3dd_project` (outil, couche 5) |
| **Designs dont celui-ci dépend** | `docs/design/workspace.md` (P0, BROUILLON, livré et accepté : DEC-091) ; les six autres designs de P1, dans leur état aux commits : `commandes.md` `1773564`, `ecs.md` `d26ac42`, `frame.md` `d740c20`, `ordonnanceur.md` `d740c20`, `reglages.md` `2b6b613`, `scene.md` `d26ac42` ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité. Ils dépendent aussi de celui-ci (§3.9). |

Sources de ce design, lues le 2026-11-17 : les specs ci-dessus ; `docs/plan/P1-coeur.md` (y
compris « Reçu de P0 » et « Des modules que le projet choisit », DEC-101) ;
`docs/design/workspace.md` et `docs/rapports/RAPPORT-P0.md` ; les décisions DEC-091 à
DEC-101 ; le source des candidates (registre de Cargo, versions citées en §10) ; le source
de la bibliothèque de maths de Trillion3D (`packages/math/rust` du dépôt du moteur web,
commit `4daee7ff4c`, lecture seule) ; des recherches sur le web citées là où elles servent.
Rien ici ne vient du source d'Unreal : les constats sur Unreal sont ceux des specs.

## 1. Objectifs et non-objectifs

Ce design pose ce sur quoi tout le moteur s'appuie, à un seul endroit (DEC-072) :

- **la mémoire** : l'allocateur global, une durée de vie de frame qui a son allocateur
  partout, les pools à handles générationnels, des conteneurs dont la capacité ne baisse
  jamais sans qu'on le demande, des compteurs par étiquette présents aussi dans un build
  livré, le vidage des caches du moteur (la capacité qu'il garde) piloté par commande et
  par la pression du système, et l'allocateur de comptage qui fait tenir C-2 ;
- **les types de base** : handles générationnels, identifiants stables, noms internés,
  temps, erreurs à code stable, journal interrogeable par commande et sans allocation sur
  un chemin chaud ;
- **les maths communes** (`t3dd_math`) et le choix mesuré de ce qu'il y a dessous ;
- **les modules (DEC-101)** : ce qui est le socle et ce qui est un module au choix ; la
  déclaration des modules d'un projet par des données ; le jeu de modules actifs par
  défaut ; la façade qui n'assemble que les modules choisis sans dépendre des autres ;
  l'ordre de démarrage tiré du graphe des modules présents et l'arrêt inverse ; le
  contrôle qui prouve qu'un module non choisi n'est pas dans l'exécutable ;
- **la façade du moteur** (`t3dd_engine`) ;
- la place de chaque besoin commun (§3.8) et ce que ce design fournit aux six autres
  designs de P1 (§3.9) ;
- **le multijoueur par défaut** (DEC-136) : les compositions de modules (solo, en réseau,
  serveur dédié), les rôles d'un même programme, la place de `math.deterministic` (§3.12).

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Topologie du processeur, placement des threads, workers, vol de travail, files de tâches | `ordonnanceur.md` (`t3dd_topology`, `t3dd_tasks`) |
| Stockage des composants, entités, détection de changement | `ecs.md` ; ce design fournit les handles et les pools |
| Boucle de frame, pas fixe, anneau des frames en vol | `frame.md` ; ce design fournit les tampons de frame et les types de temps |
| Registre de commandes, schémas, terminal, MCP, UTCP ; forme des codes d'erreur sur le fil | `commandes.md` ; ce design fournit `ErrorCode` et déclare ses commandes |
| Registre de réglages, portées, profils | `reglages.md` ; ce design déclare ses réglages |
| Format du document de scène, identités dans une scène | `scene.md` ; ce design fournit `StableId` et `ContentHash` |
| Taille d'un jeu livré avec et sans chaque module, publiée | P7, `application-native.md` (`bench/build-application`) ; P1 en fait la preuve sur l'exemple (§12) |
| Rechargement à chaud d'un module | P7, `code-de-jeu.md` (EX-8 et EX-9 de `modules-et-build`) ; le cycle de vie posé ici (§3.7) est celui qu'il reprendra |
| Allocateurs de mémoire GPU | P2, `gpu.md` |

**En quoi ce système fait mieux qu'Unreal.** Le socle ne touche pas à l'image : C-11 est
sans objet. Il touche au temps de frame (C-10) par trois voies : aucune allocation du tas
global dans une frame, des maths choisies boucle par boucle par la mesure, et un moteur
qui n'embarque ni ne démarre ce que le projet n'a pas choisi. Leur effet sur C-10 se lira
sur les bancs `cmp-*` à partir de P3 ; en P1 il se montre par les critères ci-dessous.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Une durée de vie de frame a son allocateur **partout**, exprimée par le type ; aucune allocation du tas global sur le chemin d'une frame, dans tout le moteur et pas seulement dans le rendu | `MEM-F1` : allocateur général par défaut, allocateurs de frame concentrés dans le rendu | C-2, test bloquant (`bench/alloc-frame`), seuil 0 |
| Les compteurs mémoire par étiquette existent **dans le build livré**, sans aucune opération ajoutée sur une allocation du chemin chaud | `MEM-F5` : suivi par étiquette absent des versions finales, quatre points de synchronisation par allocation en développement | test « coût nul » : nombre d'opérations sur les compteurs pendant une frame chaude = 0 ; `bench/alloc-frame` publie le temps de frame avec et sans les compteurs (écart attendu : dans le bruit) |
| Le **vidage des caches** (la capacité que le moteur garde) se pilote et se lit par commande, et **réagit à la pression mémoire du système** ; la quantité rendue se lit. Ce n'est pas un retour plus précoce des blocs libres : chez Unreal aussi, un bloc entièrement libre et une grande allocation repartent au système tout de suite ; ce qui y manque, c'est le pilotage du vidage des caches et la réaction à la pression | `MEM-F14`, CL-1 : vidage des caches seulement en fin de purge du ramasse-miettes et aux changements de niveau ; pression lue mais jamais exploitée sur Mac ; aucune commande ne déclenche le vidage | test : `memory.trim` puis `memory.status` montre la capacité rendue par chaque cible ; pression simulée par commande → les caches inscrits sont vidés |
| Une grande donnée de frame ne coûte aucun appel au système, frame après frame | `MEM-F11`, CL-14 : couple d'appels système sans cache au-delà de 128 Kio | `bench/alloc-frame` : nombre d'allocations du tas global par frame en régime établi = 0, y compris pour des tampons de plusieurs Mio ; banc `prep-memoire` A3 |
| Un module non choisi n'est ni compilé ni lié ; l'ordre de démarrage vient du graphe des modules présents, les modules indépendants démarrent en parallèle, l'arrêt suit l'inverse de l'ordre de démarrage, le même à chaque lancement | `BLD-F10`, CL-10, CL-11 : listes de chargement écrites à la main, phases à gros grain, ordre de table de hachage dans une phase, démarrage séquentiel | contrôle `project.module.check_presence` sur `p1-simulation` (graphe résolu pour les options inscrites dans le binaire, §3.6 et §12) ; test d'ordre de démarrage ; temps de démarrage des modules publié (§12) |

## 2. Exigences reprises des specs

### `core-memoire-conteneurs.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` aucune allocation sur le chemin chaud ; durée de vie exprimée par le type ou l'API | §6.1 : quatre durées de vie, quatre types ; C-2 (§12) |
| `EX-2` l'appelant déclare la durée de vie et le thread propriétaire | §6.1 : `TaskScratch` (une tâche, dans l'arène du worker qui l'exécute), `FrameBuffer<T>` (frame en vol, ou jusqu'à la frontière), `Pool<T>` (objet), tas (durable, chargement seulement) |
| `EX-3` libération depuis un autre thread correcte, sans verrou global | allocateur global mimalloc (listes libres par page, libération distante sans verrou global) ; les arènas ne se libèrent jamais objet par objet. **Mesuré** (`prep-memoire` A2, §12 « Résultats de `prep-memoire` ») : la libération par un autre thread est correcte (aucun lancement en échec, 10 000 blocs par échantillon) ; sa vitesse ne se lit pas sur la machine chargée de la mesure (toutes les comparaisons à 4 paires dans le bruit, écarts interquartiles jusqu'à 303 ns pour des médianes de 47 à 228 ns, système et mimalloc 3 et 2) `[à mesurer : machine calme, prep-memoire A2]` : par le complément 1 de la demande si le mainteneur retient la question 10 (a) ; sinon, au rapport de P1, par la mesure sur machine calme que DEC-103 garde possible. D'ici là, `EX-3` repose sur la correction mesurée et sur la conception de mimalloc, pas sur une vitesse |
| `EX-4` grandes allocations sans verrou partagé avec les petites | mimalloc ne prend pas de verrou global pour les grandes allocations (segments et arènas par thread) ; **mesuré** par A3 à 8 threads (§12) : mimalloc 3 dans le bruit face au système et à mimalloc 2 sur les quatre charges ; face à snmalloc et à jemalloc, dans le bruit sur trois charges et **plus rapide hors du bruit** sur la croissance jusqu'à 64 Mio (9 448 µs par cycle contre 23 516 pour snmalloc, seuil du bruit 5 696 ; contre 22 122 pour jemalloc, seuil 7 423) |
| `EX-5` page réelle de 16 Kio, sans perte | §6.3 : tailles de blocs d'arène et de pool en multiples de la page lue au démarrage ; vérifié sur la machine (`hw.pagesize` = 16 384, relu le 2026-11-17) |
| `EX-6` rétrécissement explicite uniquement | §6.2 : `FrameBuffer<T>` et `RetainedVec<T>` n'offrent **aucune** opération qui libère, sauf `release_capacity`, appelée par l'étape `trim` de leur propriétaire (§6.4) |
| `EX-7` suivi par étiquette en version finale, coût borné et mesuré | §6.5 : compteurs tenus par nos conteneurs, mis à jour sur les seuls événements de bloc (froids) ; coût sur le chemin chaud : nul, prouvé par test |
| `EX-8` statistiques lisibles par commande | §9 : `memory.status`, `memory.info`, `memory.tag.list`, `memory.arena.list`, `memory.pool.list` |
| `EX-9` pression mémoire consommable par les caches | §6.4 : `PressureWatcher`, événement `memory.pressure.changed` ; chaque module en marche reçoit l'étape `trim` de son cycle de vie, au point de service, avec un accès exclusif à ce qu'il possède |
| `EX-10` noms internés comparés par identifiant, sans verrou en lecture | §3.4 : `NameId` (32 bits) ; lecture du texte sans verrou (stockage en ajout seul) ; internement hors frame |
| `EX-11` conteneurs contigus, au plus un accès hors tableau par recherche | `FastMap` : table à adressage ouvert (hashbrown), éléments dans la table ; `Pool<T>` : des blocs, un accès de plus à une petite table de blocs (§6.2) |
| `EX-12` commit et decommit exposés sur la réservation d'adresses | **pas en P1** : aucune de nos structures ne réserve d'espace d'adressage ; l'allocateur global le fait pour nous. Le premier besoin (tas d'assets, P4) sera conçu par `io-et-streaming.md`, qui cherchera d'abord une interface sûre (une bibliothèque éprouvée qui réserve, engage et rend des pages derrière une API sans `unsafe`) et ne demandera une crate-frontière que si rien ne convient, recherche écrite à l'appui (DEC-083). Le compteur « résident » est documenté : §6.4 |
| `EX-13` grandes allocations de frame sans appel système chacune | §6.2 : arène de worker gardée à sa taille de régime ; pool qui grandit d'un bloc ; tampons de frame à capacité gardée ; A3 mesure l'allocateur global |
| `EX-14` messages entre threads sans nœud par message | `BoundedQueue<T>` (`crossbeam-queue`), `SpscRing<T>` (`rtrb`), `SequencedRing<R>` (chez nous) : capacité fixée à la création (§3.4) ; le journal et les commandes s'en servent |
| `EX-15` conteneur de recherche par défaut contigu, contrat d'indices documenté | `FastMap` : indices non stables ; `Pool<T>` : handles stables. Les deux contrats sont écrits dans leur rustdoc (§4) |
| `EX-16` réservation d'adresses documentée, échec défini | nous ne réservons rien ; ce que mimalloc 3 réserve se lit par `memory.info`. **Mesuré** (`prep-memoire` A6 et A5, §12) : à l'entrée de `main`, une empreinte de 1,61 Mio et un résident de 2,31 Mio ; première allocation de 16 octets 1,56 µs, de 1 Mio 2,13 µs (médianes sur 20 processus) ; après 1 Gio alloué puis libéré, son rapport compte 2 052 Mio réservés et 1 033 Mio engagés. Un échec d'allocation est fatal par défaut (comme `std`), la variante faillible est `try_reserve` |

| Question | Réponse |
|----------|---------|
| `Q-1` une stratégie d'allocateur général, ou plusieurs ? | Un allocateur général (mimalloc), et la durée de vie choisit l'allocateur **par le type** (§6.1), pas par une option de build. |
| `Q-2` durée de vie du cache par thread, qui possède ceux d'un worker ? | Les caches par thread sont ceux de mimalloc, liés au thread, rendus à sa fin. Les arènes de tâche appartiennent à la boucle de chaque worker (§6.1, contrat avec `ordonnanceur.md`, essai à l'appui). |
| `Q-3` suivi par étiquette en finale : granularité, coût ? | Par étiquette déclarée par un module, au grain du bloc (arène, pool, tampon), pas de l'objet ; coût nul sur le chemin chaud (§6.5). |
| `Q-4` indépendance des conteneurs vis-à-vis de l'allocateur global ? | Les conteneurs durables utilisent l'allocateur global ; les données de tâche, une arène. Les tables de `t3dd_collections` acceptent une arène (`allocator-api2`, déjà pris par hashbrown et bumpalo) ; `BitSet` est un conteneur durable (amendement 12). |
| `Q-5` format des noms internés, casse ? | `NameId` sur 32 bits ; une seule table, **sensible à la casse** ; aucun double exemplaire. Là où une insensibilité à la casse sert (saisie au terminal), la surface normalise avant d'interner (`commandes.md`). |
| `Q-6` decommit « réutilisable » ou ferme sur Apple ? | **« Réutilisable »** (le défaut de mimalloc) : **lecture de l'architecte sur la mesure de snmalloc, à confirmer par Q-A3 bis** (complément 2 de la demande, qui relève `Reclaimable` après une purge de mimalloc lui-même ; Q-A4, §12 « Résultats de `prep-memoire` »). Pour mimalloc 3, la règle de la demande est **sans objet** : rien n'a quitté l'empreinte en 5 s (G = 0 Mio dans les 10 processus du mode actif, sous le seuil de 10 % de la mémoire libérée) ; ce qui n'a pas été rendu relève de Q-A3 (question 11 du §13). Le même appel du système a été mesuré sur la même machine par snmalloc, qui rend par `madvise(MADV_FREE_REUSABLE)` comme mimalloc (lu dans leurs deux sources : la couche Apple de snmalloc, `pal_apple`, snmalloc 0.7.6 ; la fonction `_mi_prim_decommit` de mimalloc 3.3.2) : 1 020 Mio sortis de l'empreinte dès la libération, résident inchangé, et **1 020 Mio de plus comptés reprenables** par macOS (colonne `Reclaimable` de `/usr/bin/footprint`) : 100 % de G, au-delà des 90 % de la règle. Lecture de l'architecte, écrite : ce que fait cet appel ne devrait pas dépendre de l'allocateur qui le fait, donc « réutilisable » devrait suffire, sans crate-frontière qui rende la mémoire « fermement » ; Q-A3 bis le vérifie sur mimalloc. Conséquence pour `memory.status` (§6.4) : sous macOS, la mesure qui compte est l'empreinte ; le résident ne montre rien de ce qui est rendu ainsi (snmalloc : 0 Mio de résident rendu pour 1 020 Mio d'empreinte rendue). |
| `Q-7` plafond des index de conteneurs ? | `u32` pour un handle (4 milliards d'emplacements par pool) ; `usize` partout ailleurs, conversions vérifiées (`try_from`). |
| `Q-8` durée de vie des données de frame partagées entre threads ? | Ni marque LIFO à la main, ni comptage de références. Une donnée de travail est une référence de l'arène de tâche : le compilateur refuse qu'elle survive à la tâche (§6.1, essai compilé). Le partage entre tâches d'une même étape n'est exprimable en Rust sûr que par une portée de l'ordonnanceur ; sinon, ce qui passe d'une tâche à une autre, ou d'un étage de la frame en vol à un autre, vit dans un `FrameBuffer<T>` possédé par son producteur ou par l'emplacement de frame. |
| `Q-9` indices stables ou contiguïté pour la table par défaut ? | La contiguïté (`FastMap`) ; quand il faut des indices stables, `Pool<T>`. |
| `Q-10` exploiter la pression mémoire du système ? | Oui (§6.4). |

### `modules-et-build.md` (ce que P0 lègue, « Reçu de P0 »)

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` petites crates acycliques vérifiées | déjà tenue par P0 (`crate-graph`) ; ce design ajoute la règle « aucune crate du socle ne dépend d'un module » (§3.6) |
| `EX-2` dépendances publiques et privées distinguées | §3.6 : `public-deps` déclarées dans `[package.metadata.t3dd]`, contrôlées par `crate-graph` ; l'option `public = true` de Cargo n'est pas stable (objectif du projet Rust pour 2026 : https://rust-lang.github.io/rust-project-goals/2026/pub-priv.html, lu le 2026-11-17) : on y passera quand elle le sera |
| `EX-3` hôte, phase, plateformes déclarés par données | §3.6 : `[package.metadata.t3dd.module]` de chaque crate de module : `hosts`, `platforms`, `requires`, `active-by-default`, `initial-state`. Pas de « phase » : l'ordre vient du graphe (EX-4) |
| `EX-4` ordre de démarrage tiré du graphe ; arrêt inverse | §3.7 : tri topologique des modules **présents**, départage par nom, niveaux démarrés en parallèle, arrêt dans l'ordre inverse de ce tri (rang décroissant, puis nom décroissant) : le même à chaque lancement |
| `EX-5` liaison dynamique en dev | renvoi : rapport de P1 (mesure avec du vrai code, « Reçu de P0 ») et P7 |
| `EX-6` modifier un module feuille ne recompile que lui | un module est une feuille pour le moteur : la façade n'en dépend pas (§3.6) ; seul le jeu qui le choisit se relie |
| `EX-7` pas de génération de code séparée et bloquante | la liste des modules d'un jeu est un fichier généré **et versionné** par `project.module.generate` (outil `t3dd`), jamais par un script de build (§3.6) |
| `EX-8` itération à chaud | renvoi P7 |
| `EX-9` un rappel de cycle de vie identique dans tous les scénarios | §3.7 : six étapes, `declare`, `prepare`, `install`, `trim`, `settings_changed`, `stop`, les mêmes au démarrage, à l'allumage par commande, et (P7) au rechargement |
| `EX-10` froid, incrémental, socle, sans changement : mesurés, seuils fixés | §12 : **aucun seuil promis avant la mesure** (DEC-111) ; l'objectif est le plus rapide possible ; la première mesure sur du vrai code (« socle » comprise) se publie au rapport de P1, qui propose alors les seuils au mainteneur. C-1 (5 s en incrémental) reste le critère du brief |
| `EX-11` cache partageable | renvoi : rapport de P1 (« Reçu de P0 ») |
| `EX-12` définitions déclaratives, analysables sans exécuter de code | §3.6 : tout ce que `xtask` lit vient de `cargo metadata` |

| Question | Réponse |
|----------|---------|
| `Q-1` granularité d'un module | Un module = une fonctionnalité qu'un projet peut ne pas prendre (DEC-101) ; une crate de module peut en avoir d'autres derrière elle (ses crates internes ne sont pas des modules). |
| `Q-2` propagation d'un changement du socle | `t3dd_base` sans dépendance du moteur, API stable, sans générique lourd ; mesure « socle » publiée (§12). |
| `Q-3` modules rechargeables à chaud, contrat de migration d'état | renvoi P7 (`code-de-jeu.md`) ; le cycle de vie en six étapes posé ici (§3.7) est celui que le rechargement reprendra, sans septième rappel. |
| `Q-4` module ajouté ou retiré sans recompiler le moteur | Le moteur ne se recompile pas : seul le jeu se relie (§3.6). |
| `Q-5` ordre relatif des modules sans phases | Par `requires` (données) ; jamais par un nombre de priorité. |
| `Q-6` politique de cache de build et reproductibilité | renvoi : rapport de P1 (« Reçu de P0 », mesure avec du vrai code) puis P7 (`application-native.md`). |
| `Q-7` budget de démarrage dû aux modules | Ce n'est pas un défaut du moteur : la durée dépend de la machine. **Sur la machine de mesure du moment** (le M2 Max, DEC-148 point 3), critère du banc annoncé `bench/demarrage` : 20 ms pour `p1-simulation`, étapes `declare`, `prepare` et `install` comprises, hors chargement de la scène. **Sur une autre machine de mesure**, ce chiffre ne vaut pas (un chiffre d'une machine ne vaut pas pour une autre, DEC-148) : sa première série publie la durée, avec la machine, la commande et le commit, et le rapport du chantier qui l'ajoute propose son propre seuil au mainteneur ; d'ici là, la durée s'y publie sans seuil. Hors des machines de mesure, la durée se publie sans seuil. Dans le moteur, seul un **seuil d'avertissement** existe, `engine.module_prepare_warn_ms` (§9), qui ne règle aucune charge. |
| `Q-8` binaire modulaire pour l'éditeur ? | Un seul modèle de liaison, statique (workspace.md). L'éditeur d'un projet se construit avec les modules du projet (P3b). |

### Le chapeau `core.md`

« La limite entre mémoire de frame, mémoire de pool et mémoire durable » : §6.1.

## 3. Architecture

### 3.1 Les crates du socle

```text
couche 0  t3dd_base         handles, identifiants, temps, erreurs,       (std ; une seule dépendance tierce : quanta, Q-D1 revue)
                            noms et hôtes des modules (KnownModule)
          t3dd_math         maths communes                                (base ; glam, wide)
          t3dd_alloc        allocateur global, arènas, tampons, pools,    (base ; mimalloc, bumpalo, memory-stats ;
                            étiquettes, pression, retour au système        lecture de la machine : §6.3)
          t3dd_collections  tables, noms internés, files et anneaux,     (base, alloc ; hashbrown,
                            petits conteneurs, empreinte de contenu        crossbeam-queue, rtrb, boxcar, arrayvec)
          t3dd_journal          journal du moteur, sans allocation ni dispute  (base, collections)
          t3dd_profiling    livré en P0
          t3dd_topology     ordonnanceur.md
couche 1  t3dd_module       descripteurs, annuaire et cycle de vie des modules (tasks, ecs, frame, command, settings)
          …                 tasks, ecs, reflect, frame, command, settings, scene : leurs designs
couche 5  t3dd_engine       façade : socle + modules que le jeu lui passe (socle seul ; getrandom)
          t3dd_project      outil : liste des modules d'un jeu, catalogue, preuves (jamais dans un hôte)
```

Quatre crates s'ajoutent au découpage provisoire (DEC-015), chacune pour une raison
chiffrable ; le mainteneur les a acceptées (DEC-108, question 4 du §13) :

| Crate demandée | Couche | Pourquoi une crate à part |
|----------------|:---:|---------------------------|
| `t3dd_collections` | 0 | le brief demande de placer « hachage, adressage par contenu, noms internés, conteneurs propres au moteur » (§3.8) ; ils ont des dépendances (hashbrown, crossbeam-queue) que `t3dd_base` ne doit pas porter : `t3dd_base` ne garde qu'une dépendance tierce, `quanta` (Q-D1, §3.3), donc sa recompilation, qui touche tout le moteur (mesure « socle », `BLD-F1`), reste la plus courte possible |
| `t3dd_journal` | 0 | le journal du moteur dépend des anneaux de `t3dd_collections` ; le mettre dans `t3dd_base` créerait un cycle. Une crate à part permet aussi un lot à part (§14) |
| `t3dd_module` | 1 | les modules vivent de la couche 1 (`scene`) à la couche 5 (`link`, à côté de la façade) et aucun ne peut dépendre de la façade ; le contrat qu'ils implémentent doit vivre plus bas, à la plus basse couche où vit un module, là où il peut nommer le monde, l'ordonnanceur, les commandes et les réglages qu'un module reçoit au démarrage |
| `t3dd_project` | 5 (outil) | les commandes `project.module.*` servent un jeu hors du dépôt du moteur : leur logique (lecture de `cargo metadata`, génération, preuve de présence) ne doit entrer dans aucun hôte ; l'outil `t3dd` la lie (`commandes.md` §3.1) |

Graphe dans la couche 0, sans cycle : `t3dd_base` ← `t3dd_alloc` ← `t3dd_collections` ←
`t3dd_journal` ; `t3dd_base` ← `t3dd_math`, et rien d'autre du moteur sous les maths
(amendement 2 : les maths calculent les courbes de transfert dont `t3dd_base` possède le nom,
§3.13). Aucune de ces crates n'a de
script de build (DEC-094) ; leurs dépendances tierces en ont (`libmimalloc-sys`, `blake3` :
§10).

### 3.2 Module au choix ou socle (DEC-101)

**Le socle est toujours présent ; tout le reste est un module.** Le socle est ce dont tout
dépend et sans quoi aucun projet ne tourne, même un serveur sans fenêtre :

| Partie du socle | Crates | Pourquoi elle ne peut pas être un module |
|-----------------|--------|------------------------------------------|
| types de base, mémoire, maths, collections, journal du moteur, profilage, topologie | toute la couche 0 | chaque crate du moteur en dépend |
| tâches, ECS, réflexion, frame, commandes (avec l'historique d'annulation générique), réglages | `t3dd_tasks`, `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros`, `t3dd_frame`, `t3dd_command`, `t3dd_command_macros`, `t3dd_settings`, `t3dd_settings_macros` (`reglages.md` §3.2) | un projet sans eux n'a ni monde, ni boucle, ni pilotage (règles n°3 et n°4) |
| le contrat des modules et la façade | `t3dd_module`, `t3dd_engine` | ce sont eux qui assemblent les modules |

**Tout ce qui n'est pas dans cette table et qui tourne dans un hôte est un module**, y
compris la fenêtre et le GPU : un serveur de jeu sans rendu ne les prend pas. En P1, deux
modules :

- **`link`** (`t3dd_link`, couche 5), le point d'entrée par lequel un outil pilote un hôte
  (`commandes.md` §3.2) : pris par défaut **avec la marque `test`** (ci-dessous, DEC-113 ;
  `commandes.md` §3.2.3) : présent et allumé au lancement d'un hôte de développement,
  présent et éteint au lancement d'un jeu préparé en sortie « test », absent d'un jeu
  préparé en sortie « production » ;
- **`scene`** (`t3dd_scene`, couche 1), le document de scène : **module au choix, actif par
  défaut**, hôtes `editor`, `tool`, `game` et `server` (tour d'accord final, point 11 ; `server`
  depuis DEC-136 : un serveur dédié charge ses niveaux, `scene.md` §3.2),
  comme le mainteneur l'a décidé (question 1 de `scene.md`, DEC-108). Un serveur ou
  un jeu qui ne charge que des données cuites (P4) peut s'en passer. Le domaine de commandes
  `scene` lui appartient ; l'historique d'annulation générique (`history.*`) reste au socle,
  dans `t3dd_command`.

**Un module présent en développement et absent du jeu livré** (`scene.md`, attente 3 ; la
conception revient à ce design, la commande de préparation d'un jeu livré à
`application-native.md` en P7). Le mainteneur a retenu une marque par module, posée par
commande (DEC-108, question 9 du §13). Elle sert aussi les **deux sorties d'un jeu livré**,
« test » et « production » (DEC-113, `commandes.md` §3.2.3) : en « test », le pilotage
(`link`) est présent, éteint au lancement, avec les explications des commandes ; en
« production », il est retiré avec elles, pour que le jeu reste léger.

La marque d'un module pris, `only_in`, a trois valeurs :

| Marque | Développement (outil `t3dd`, éditeur) | Jeu livré, sortie « test » | Jeu livré, sortie « production » |
|--------|:---:|:---:|:---:|
| `all` (défaut) | présent | présent | présent |
| `test` | présent | présent | **absent** |
| `development` | présent | **absent** | **absent** |

Le choix est une donnée du manifeste du jeu, comme tout choix de module : la dépendance
Cargo d'un module marqué y est **facultative** et rattachée à une option du jeu.
Deux options : **`t3dd-development`**, que l'outil `t3dd` active pour tout build de
développement ; **`t3dd-test`**, que `t3dd-development` implique et que la préparation en
sortie « test » active seule. La sortie « production » n'active aucune des deux. Un module
marqué `development` dépend de `t3dd-development`, un module marqué `test` de `t3dd-test`.
L'auteur choisit la sortie à chaque préparation (P7). DEC-113 veut aussi qu'il puisse
« ajuster module par module » : **tranché par le mainteneur (DEC-224, question 17 (a))**,
il ajuste en changeant la marque d'un module dans le projet, par `project.module.set` (§9) ou
par la fenêtre des modules de l'éditeur (DEC-110, §9 « Dans l'éditeur »), et non par une
option de préparation propre à chaque module.

**La marque par défaut d'un module à sa prise.** Un module peut la déclarer dans son
manifeste, `default-only-in` (§3.6, point 1) ; `link` y écrit `test`. `project.create` et
`project.module.add` sans `only_in` l'appliquent ; à défaut de la clé, `all`.

| Ce qui le porte | Comment |
|-----------------|---------|
| le manifeste du jeu | `project.module.add {"name": "scene", "only_in": "development"}` écrit la dépendance en `optional = true` et l'ajoute à l'option `t3dd-development` ; `only_in: "test"` l'ajoute à `t3dd-test` ; `project.module.set {"name", "only_in"}` fait passer un module déjà pris d'une marque à l'autre |
| la liste générée | `project.module.generate` écrit l'entrée de ce module sous `#[cfg(feature = "t3dd-development")]` ou `#[cfg(feature = "t3dd-test")]` ; l'annuaire, lui, le nomme toujours (une commande `scene.*` dans un jeu livré répond « module absent », pas « commande inconnue ») |
| la preuve | `project.module.check_presence` sur le binaire livré : il lit dans le binaire la marque de construction (§3.6 : modules présents et options avec lesquelles il a été construit), puis le graphe résolu pour ces options ; un module marqué est absent **sans** son option, présent avec ; la réponse dit aussi si les **textes des commandes** sont présents ou absents (ligne suivante) |
| ce qui n'est pas un module : les explications des commandes | `commandes.md` (§3.2.3) les rattache à **`t3dd-test`** : cette option du jeu active l'option `descriptions` de `t3dd_reflect`. Elles sont donc présentes en développement et en sortie « test », absentes en sortie « production » ; la marque de construction le porte, et `project.module.check_presence` le rend (« textes : présents » ou « absents ») |
| le jeu livré | la sortie « production » n'est jamais construite avec l'une des deux options, la sortie « test » seulement avec `t3dd-test` (P7) ; la règle DEC-099, précisée par DEC-117, tient : les deux options compilent sur les trois systèmes, aucune n'est propre à une plateforme |
| `crate-graph` et `project.module.check` | refusent qu'un module marqué `development` soit requis (`requires`) par un module marqué `test` ou `all`, et qu'un module marqué `test` soit requis par un module marqué `all` |

Pourquoi une option du jeu et pas un profil de compilation : un profil de Cargo ne règle que
la compilation (optimisation, informations de débogage, édition de liens…) et ne choisit
aucune dépendance ni option (référence des profils de Cargo,
https://doc.rust-lang.org/cargo/reference/profiles.html, section « Profile settings », lue le
2026-11-17). Une dépendance facultative, elle, n'est compilée que si une option l'active
(https://doc.rust-lang.org/cargo/reference/features.html, « Optional dependencies », même
date) ; elle se lit dans le manifeste, se vérifie par `cargo metadata`, dont le graphe résolu
ne liste pas une dépendance facultative inactive et qui prend les options du jeu
(`--features`, `--no-default-features`) et sa cible (`--filter-platform`), mais aucun profil
(https://doc.rust-lang.org/cargo/commands/cargo-metadata.html, même date) ; elle ne demande
aucun script de build.

**Ce qui changerait si ces faits changeaient.** Le mécanisme repose sur trois faits de
Cargo : (1) une dépendance facultative inactive n'est ni compilée ni dans le graphe résolu ;
(2) les options s'unifient entre paquets construits **dans une même invocation**
(https://doc.rust-lang.org/cargo/reference/resolver.html, « Features », même date) : le jeu
livré se construit donc seul, jamais avec `--workspace` à côté d'un outil qui active
`t3dd-development` ou `t3dd-test` ; (3) le profil ne choisit pas de dépendance. Si (1)
changeait, la preuve passerait à la marque inscrite dans le binaire seule (§3.6) ; si (2)
s'élargissait, la commande de préparation de P7 garderait une invocation par jeu et par
sortie, ce qu'elle fait déjà ; si (3) changeait (des dépendances par profil), le profil
pourrait remplacer les options, sans rien changer pour l'auteur, qui ne voit que la marque
`only_in` d'un module.

**Les outils ne sont pas des modules.** `t3dd_cli`, `t3dd_mcp` et `t3dd_utcp` vivent dans le
programme `t3dd`, jamais dans un hôte (`commandes.md` §3.1) ; de même `t3dd_cook`,
`t3dd_import`, `t3dd_bundle`, `t3dd_export_web`, `t3dd_project` et `xtask`. Ils déclarent l'hôte « outil » et
`crate-graph` refuse qu'ils entrent dans le graphe d'un jeu. L'éditeur et ses outils
déclarent l'hôte « éditeur ».

**Le jeu de modules actifs par défaut** d'un nouveau projet n'est **écrit nulle part à la
main** : c'est l'ensemble des crates de module dont les métadonnées portent
`active-by-default = true` pour l'hôte « jeu ». Chaque design dit si son module l'est, et
pourquoi (gabarit, §3). Ce que ce jeu doit contenir est une **décision de produit** du
mainteneur, prise le 2026-11-17 : la liste conseillée, **plus la lumière indirecte**
(DEC-112, question 6 du §13). La table ci-dessous est la liste décidée ; chaque design
qu'elle nomme pose `active-by-default = true` sur son module, et sa relecture de conformité
le vérifie contre cette table. Un module qui n'est pas dans la table n'est pas pris par
défaut, sauf amendement de ce design.

| Pris par défaut dans un nouveau projet (hôte « jeu ») | Design qui pose `active-by-default = true` | Chantier |
|--------------------------------------------------------|---------------------------------------------|:---:|
| document de scène (`scene`) | `scene.md` | P1 |
| pilotage par un outil (`link`), marque `test` (§3.2 ci-dessus) | `commandes.md` | P1 |
| fenêtre, entrées, présentation : les modules `window`, `input` et `present` | `presentation.md` | P2 |
| outils de faible latence des fabricants (`vendor_latency`), chargés par le pilote, jamais liés (DEC-154, DEC-156) ; l'outil du fabricant quand le pilote l'offre, notre pilote de rythme sinon (DEC-251, question 2 de `presentation.md`) | `presentation.md` | P2 |
| carte graphique et son backend de la plateforme | `gpu.md` | P2 |
| répartiteur entre processeur et carte graphique (`offload`) | `gpu.md` | P2 |
| shaders | `shaders-et-pipelines.md` | P2 |
| rendu et géométrie | `renderer.md` | P3 |
| matériaux et éclairage | `eclairage.md` | P3 |
| mise à l'échelle de l'image | `upscaling.md` | P3 |
| niveaux de rendu | `niveaux-de-rendu.md` | P3 |
| ombres | `ombres.md` | P3c |
| ciel | `ciel-et-atmosphere.md` | P3c |
| image finale | `image-finale.md` | P3c |
| entrées (`input`) : dans « fenêtre, entrées, présentation » ci-dessus, nom fixé à la troisième passe | `presentation.md` | P2 |
| interface des jeux : `ui`, avec `ui_text` (la pile de texte) et `ui_access` (l'accessibilité, dont l'arbre n'est construit que quand une technologie d'assistance se connecte), troisième passe (DEC-192, §3.16) | `interface-de-jeu.md` | P3b |
| assets, lecture des fichiers, chargement progressif | `assets.md`, `io-et-streaming.md` | P4 |
| physique | `physique.md` | P5 |
| animation | `animation.md` | P6b |
| son | `audio.md` | P6b |
| code de jeu | `code-de-jeu.md` | P7 |
| **caméra de base** (`camera`) et **sauvegarde** (`save`), troisième passe (DEC-205) ; les entrées sont dans « fenêtre, entrées, présentation » | `mecaniques-de-jeu.md` | P7 |
| **effets visuels** : `effects` (la simulation) et `effects_render` (leur rendu), troisième passe (DEC-202, T-EFX-27) ; hôtes `game` et `editor`, **jamais `server`** : le serveur dédié n'en embarque aucun | designs des effets (P6b) | P6b |
| **lumière indirecte** (module de `t3dd_gi`) | `illumination-globale.md` | P10 |
| **réseau** (`net`) (DEC-136, DEC-147, §3.12) ; `server` (P9b) n'y est pas ; `project.module.suggest` conseille de retirer `net` à un jeu qui ne s'en sert pas | `reseau.md` | P9 |
| **navigation** (`nav`) et **personnages non joueurs** (`npc`), seconde passe : l'étude `etude-pnj-navigation.md` (§8) les met dans un nouveau projet ; un jeu sans personnage les retire, et `project.module.suggest` le lui dit | designs de P6d (DEC-170) | P6d |

**Modules au choix connus, hors du jeu par défaut** (seconde passe, 2026-11-18). Ces modules
n'existent pas encore ; leur nom est réservé dans l'annuaire dès qu'une crate le porte, et
leur design pose `active-by-default = false`. Les noms sont des identifiants du code, donc en
anglais (`07-conventions-rust.md`) ; les études les écrivaient en français (`pnj`, `foule`,
`pnj-langage`), la correspondance est dans la colonne de gauche. Ils sont **alignés sur les domaines
réservés** par `commandes.md` (accord de la seconde passe ; `commandes.md` §9.3 s'aligne sur cette
liste, mot pour mot) : `anim` (l'animation), `audio` (le son), `npc`, `nav`, `crowd`, `debug` (avec
`inspect`, `trace`, `replay`), `console`, `render` (le rendu), `net` (le réseau), `ui` (l'interface des
jeux), `effects` (les effets visuels), `input` (les entrées), `water` (l'eau), `traffic` (la
circulation), `editor` (l'éditeur, hôte `editor` seulement) ; un module porte le nom de son domaine
(les six derniers ajoutés à la troisième passe, §3.16 ; `commandes.md` les reprend). **Une exception,
la cession** : le domaine `world` reste **au socle** ; le module `world` (les grands mondes) ne prend que
les sous-domaines que le socle lui cède, `world.cell`, `world.source`, `world.layer`, `world.seed` et
`world.delta`, par la table `CEDED_SUBDOMAINS` de `commandes.md` §3.18.1 ; un autre sous-domaine de
`world` qu'un module voudrait prendre est refusé.

| Module (nom de l'étude) | Pourquoi hors du défaut | Marque par défaut à la prise | Chantier |
|-------------------------|-------------------------|:---:|:---:|
| `console`, la console de commandes du jeu (DEC-144) | présente dans la sortie « test », absente du jeu livré en « production » ; un jeu qui la veut chez ses joueurs change sa marque et la protège par un droit | `test` | P3b |
| `debug`, les outils de débogage, qui possède aussi les domaines `inspect`, `trace` et `replay` (DEC-144, §3.15) | rien de ses outils n'entre dans un jeu de production | `test` | P3b |
| `npc_behaviors`, les comportements de base des PNJ (patrouiller, suivre, fuir, garder une zone, errer), livrés aussi en exemples à copier (DEC-190 ; le jeu écrit les siens, en Rust ou en données) | éteint même pris : le moteur n'impose aucun comportement | `all` | P6d |
| `crowd` (`foule`), `npc_language` (`pnj-langage`, éteint même pris : DEC-172) | une foule et un personnage à modèle de langage sont des choix de jeu ; `npc_language` est mis en œuvre après P8c | `all` | P6d, P8c |
| `motion_matching`, `ik`, `face`, `crowd_anim`, `anim_learned` (éteint même pris : DEC-180) | autour du module `anim` (l'animation, nom aligné sur son domaine), pris par défaut, chacun pour les jeux qui en ont besoin | `all` | P6b, P8c |
| `vehicle`, `destruction`, `cloth`, `fluids` (DEC-176, DEC-174) | autour du module de physique, pris par défaut | `all` | P5, P6b |
| `film`, `usd`, `gltf`, `cad`, `bim`, `broadcast`, `st2110`, `ndi`, `sdi`, `genlock`, `xr`, `ar` (DEC-177, DEC-182, DEC-184) | usages hors jeu : un jeu qui ne les choisit pas ne les paie pas (DEC-101) ; ceux qui demandent un matériel sont **bloqués** là où il manque (ci-dessous) | `all` | P2, P3, P4, P6e, P7, P9c, P11 |
| `editor`, les commandes et outils de l'éditeur (DEC-207), troisième passe | **jamais dans un jeu** : hôte `editor` seulement ; seule une vue de débogage en lecture seule reste dans `debug` | `development` | P3b, P8 |
| `ui_debug` (le mode immédiat, seulement pour le débogage, DEC-030, DEC-192) et `ui_vector` (le dessin vectoriel par Vello, jamais sur le chemin du jeu, DEC-192), troisième passe | rien de l'un ni de l'autre n'est sur le chemin d'un jeu | `test` pour `ui_debug`, `all` pour `ui_vector` | P3b |
| `effects_tools`, les outils d'auteur des effets (DEC-202), troisième passe | hôte `editor` seulement | `all` | P6b |
| `world` (le chargement par cellules ; sous-domaines cédés seulement, ci-dessus), `water` (l'eau), `traffic` (la circulation), `world_gen` (l'assemblage par règles de voisinage, DEC-196), `geo` (3D Tiles, DEC-198), troisième passe | un jeu qui tient dans une scène ne les paie pas ; `project.module.suggest` propose `world` quand une scène dépasse sa taille | `all` | P6, P11 |
| `inventory`, `dialogue`, `quest`, `ability`, troisième passe (DEC-205) | éteints, proposés par le moteur quand une scène en a besoin (`project.module.suggest`) | `all` | P7 |
| `code_reload`, le rechargement du code de jeu sur le poste (DEC-203), troisième passe | **jamais dans un jeu livré** (T-NON-42) : hôtes `editor` et `tool`, plateformes de bureau seulement ; `mods` (WebAssembly, P7) à part | `development` | P7 |

**Un module présent mais bloqué** (DEC-142). Un module peut déclarer les capacités du matériel
ou du système dont il a besoin, par des **faits** (`needs = ["xr.runtime"]`, clé de son
manifeste, §3.6). Au démarrage, et à chaque changement d'un de ces faits, l'hôte des modules
les lit ; s'il en manque un, le module est **bloqué** : il est dans le binaire, il se lit par
`module.list` et `module.describe` avec la capacité qui manque et sa raison, et `module.enable`
le refuse par `module.blocked {capability, reason}`. Il n'est jamais retiré en silence ; il
s'allume de lui-même quand le fait apparaît (un casque branché, un pilote mis à jour), si son
état demandé est « allumé ». Test : `blocked_module_says_why` (§12).

Ce qu'un module de la table requiert (`requires`, le render graph par exemple) vient avec
lui : `project.create` prend les modules requis comme `project.module.add`. Laissés hors du
défaut, avec la raison : la table de la question 6 du §13 (la lumière indirecte en sort,
DEC-112).

**La lumière indirecte, d'ici P10.** Son module n'existe qu'en P10 ; d'ici là, aucune crate
ne porte encore `active-by-default` pour elle, et c'est **la ligne de la table ci-dessus qui
la nomme** dans la liste par défaut. Son design, `illumination-globale.md`, pose
`active-by-default = true` et dit le coût du module éteint et son poids (DEC-112). Un projet
créé avant l'arrivée d'un module de la table ne peut pas le prendre (il n'y a pas de crate à
dépendre) : `project.module.suggest` le signale ensuite, comme « pris par défaut dans un
nouveau projet, absent de celui-ci », à titre d'information ; l'auteur l'ajoute d'une
commande, ou d'un clic dans la fenêtre des modules (DEC-110) ; l'outil ne l'ajoute jamais de
lui-même (tranché par le mainteneur, DEC-224, question 18 (a)). Il en va de même des autres
modules de la table tant que leur chantier n'est pas livré.
### 3.3 `t3dd_base` : handles, identifiants, temps, erreurs

`t3dd_base` n'a **aucune dépendance du moteur**, et **une seule dépendance tierce** :
`quanta`, la source du **chronomètre rapide d'un fil** (`ThreadStopwatch`), retenue par la mesure
(Q-D1, ci-dessous et §12 ; revue par l'amendement 3, DEC-228 : `quanta` n'est plus la source de
l'horloge monotone, sauf dans le navigateur, §3.16 point 8). La
demande du banc la plaçait là (« quelle source de temps sous `t3dd_base` ? ») ; jusqu'à la
mesure, `t3dd_base` n'avait que la bibliothèque standard. Ce que cela coûte : `quanta` 0.13.0
et ce qu'il tire sur la cible (`libc`, `portable-atomic` ; `raw-cpuid` sur x86, `windows-sys`
sous Windows ; pour le navigateur `web-sys`, `js-sys` et `wasm-bindgen` avec ses macros, donc
`syn` ; pour WASI `wasip1` et `wasip2`), compilés une fois ; ils ne changent jamais avec le code du moteur, donc
n'ajoutent rien à une recompilation incrémentale ; la mesure « socle » de §12 le dira.

- **Handle générationnel.** `RawHandle { index: u32, generation: NonZeroU32 }`, 8 octets,
  `Option<RawHandle>` aussi (niche). Un emplacement dont la génération atteindrait
  `u32::MAX` est **retiré** au lieu de reboucler : aucune référence périmée ne peut redevenir
  valide (pas d'ABA), au prix d'un emplacement perdu tous les 4 milliards de réutilisations.
  Forme textuelle stable : `<index>v<génération>` en décimal (`17v3`), analysée sans
  allocation. Les handles typés se déclarent par une macro déclarative, `define_handle!`, qui
  produit un type concret par usage (`EntityHandle` dans `ecs.md`, par exemple) : aucune API
  publique générique sur le type pointé (D14).
- **Identifiant stable.** `StableId(u128)` : 64 bits de **graine de session**, puis 64 bits
  de rang. `t3dd_base` ne tire aucun hasard. Une source, `IdSource { seed, next }`, est une
  valeur ordinaire, sans atomique, instanciable et restaurable : son propriétaire la fait
  avancer, son état se sauve et se restaure. Elle ne se partage pas : deux créateurs
  parallèles reçoivent chacun une plage disjointe (`split`), dans un ordre fixé par
  l'appelant, jamais par l'horloge. Ce qui l'emploie (le contexte d'une commande, un script
  rejoué) est dit par `commandes.md` et `scene.md` ;
  **un script rejoué installe la sienne** (sa graine et son rang sont dans l'en-tête du
  script, `commandes.md` §3.8.3), donc rejouer depuis le même document redonne les mêmes
  identifiants. La graine de la session est fixée par le réglage `id.session_seed` ; à
  défaut, **la façade** la tire de l'entropie du système au démarrage (`getrandom` est une
  dépendance de `t3dd_engine`, jamais de `t3dd_base`, qui n'a que `quanta`).
  **Forme textuelle** (tour d'accord final, point 13) : 16 chiffres hexadécimaux minuscules,
  un tiret, 16 chiffres (`<part de session>-<rang>`, par exemple
  `3f2a9c0d81e4b7a2-0000000000000017`), stable d'une version à l'autre, lue et écrite sans
  allocation. **Le bit de poids fort de la part de session** distingue deux familles qui ne
  peuvent jamais se rencontrer : **0** pour une identité **tirée** (graine tirée de
  l'entropie ou fixée par réglage : la façade force ce bit à 0, et le réglage refuse une
  graine qui l'a à 1) ; **1** pour une identité **dérivée** (calculée à partir d'autres
  identités, par exemple par `ContentHasher` sur une chaîne d'identifiants, `scene.md` §3.8).
  Unique sans coordination entre machines (probabilité de collision entre deux graines
  tirées : 2⁻⁶³, puisqu'un bit est fixé), jamais réutilisé. Créer un `StableId` n'est **jamais sur le chemin d'une
  frame** : les objets du jeu en cours d'exécution ont des handles ; les identifiants
  stables sont ceux des objets d'un document (chargement, édition, commandes à la
  frontière, dans l'ordre total des commandes) ; aucun compteur partagé, donc aucune
  dispute.
- **Compteur de session.** `SessionCounter` : un entier monotone, à un seul propriétaire
  (numéros d'invocation, numéros d'enregistrements du journal), sans atomique ; celui qui
  doit être lu par d'autres threads le publie lui-même.
- **Temps.** Tout temps du moteur est un entier de nanosecondes : `Nanos(u64)` (instant
  depuis le démarrage, horloge monotone), `NanoDuration(u64)`, `FrameIndex(u64)`,
  `TickIndex(u64)`. **`TrackId(u16)`**, l'identifiant d'une piste, vit aussi ici (demande de
  `commandes.md` `1a9ad54` : `t3dd_command` le nomme sans dépendre de `t3dd_frame`) ; son sens
  et son allocation restent à `frame.md`. Aucun temps n'est accumulé en flottant : un rejeu à pas fixe reste exact
  (EX-11 de `core-boucle-de-frame`). **Deux horloges, chacune pour ce qu'elle tient**
  (amendement 3, DEC-228, Q-D1 revue) :
  - **`MonotonicClock`, l'horloge des instants**, lit **`std::time::Instant`**. C'est l'horloge
    de **tout instant comparé ou trié entre fils** : l'instant d'un enregistrement du journal
    (§3.5), d'un événement, d'une image, `WallClock::sample` (§3.13), tout `Nanos`. Une lecture
    prise sur un fil après qu'un autre fil a publié la sienne n'est jamais plus petite : la
    bibliothèque standard s'appuie sur l'horloge monotone du système (`clock_gettime` avec
    `CLOCK_UPTIME_RAW` sur les systèmes d'Apple, `CLOCK_MONOTONIC` sous Linux, Android et WASI,
    `QueryPerformanceCounter` sous Windows : https://doc.rust-lang.org/std/time/struct.Instant.html,
    « Underlying System calls » et « Monotonicity », lu le 2026-11-20), et l'essai de DEC-228 n'y
    trouve aucun recul. Coût : **environ 17 ns** par lecture sur la machine de mesure (17,28 ns,
    écart interquartile 0,14 ns, `prep-memoire` D1). `start` ne fait plus d'étalonnage : il prend
    l'origine de `Nanos`. Exception : dans le navigateur (`wasm32-unknown-unknown`), où
    `std::time::Instant::now` panique, `MonotonicClock` lit `quanta` sur l'horloge de la page
    (§3.16 point 8).
  - **`ThreadStopwatch`, le chronomètre d'un fil**, lit **`quanta`** (`quanta::Instant::now()`,
    `default-features = false`) : **1,29 ns** par lecture (écart interquartile 0,05 ns), 13,4 fois
    moins cher que `std`, hors du bruit (`prep-memoire` D1, §12). Il ne mesure **qu'une durée sur le
    fil qui l'a lancé** : profilage, chronos internes, une boucle d'attente bornée en temps. Il ne
    rend **jamais un instant**, seulement des `NanoDuration`, et **son type n'est ni `Send` ni
    `Sync`** (un champ `PhantomData<Rc<()>>`, en Rust sûr) : le compilateur refuse de le passer
    ou de le partager à un autre fil, donc deux de ses lectures prises sur deux fils ne peuvent pas
    être comparées. Une durée, elle, se publie librement : elle a le même sens sur tous les fils.
  - **Pourquoi pas `quanta` partout** (Q-D1, première réponse) : sur la machine de mesure, `quanta`
    lit le compteur système du processeur (registre `cntvct_el0`, `src/clocks/counter.rs`) **sans
    barrière**. Le processeur peut lire ce registre avant les accès mémoire qui le précèdent dans le
    programme : l'architecture ARM demande une barrière d'instructions (`isb`) avant la lecture, ou
    le registre auto-synchronisé `cntvctss_el0` d'Armv8.6 (FEAT_ECV), pour l'ordonner (série de
    correctifs du noyau Linux pour Armv8.6, « removing the need for an ISB »,
    https://lkml.iu.edu/hypermail/linux/kernel/2108.1/01019.html, lue le 2026-11-20). Même chose sur x86-64 : `rdtsc` « n'est pas une instruction sérialisante », il faut
    un `lfence` avant (https://www.felixcloutier.com/x86/rdtsc, lu le 2026-11-20). Mesuré (essai de
    DEC-228, 8 fils × 100 000 lectures, `release`) : une lecture prise sur un fil sortait plus petite
    qu'une lecture **publiée avant elle** par un autre fil **61 760 et 64 825 fois** sur deux essais,
    **jusqu'à 959 ns** ; sur un même fil, aucun recul. La première mesure de `prep-memoire` (0 recul
    sur 10⁸ appels) ne comparait que des lectures d'un même fil (chaque fil à sa lecture
    précédente : `bench/prep-memoire/kernels/src/part_d.rs`, fonction `monotony`). Ajouter la barrière demanderait de
    l'assembleur en ligne, donc `unsafe` et une crate-frontière, refusées (DEC-083, DEC-228).
  **L'étalonnage de `quanta` se fait au premier appel, une fois par processus** : au moins 500 tours
  d'une microseconde, au plus 200 ms (constantes de `src/lib.rs`) ; la façade le déclenche par
  `ThreadStopwatch::calibrate()` à la première étape du démarrage (§3.7), avant tout fil du moteur,
  jamais dans une frame, et `bench/demarrage` en publie la durée. Sur une cible sans compteur,
  `quanta` retombe de lui-même sur l'horloge du système. Seul `t3dd_base` nomme `quanta` : aucune
  autre crate ne la met dans son manifeste, sans quoi un `quanta::Instant`, lui `Send`, pourrait
  passer d'un fil à l'autre (revue de conformité).
  **L'heure du monde**, pour l'audit et les fichiers (`commandes.md`), est un autre type,
  `UtcTime(i64)` (nanosecondes depuis l'époque Unix, en temps universel), lue par
  `UtcClock::now()` (`std::time::SystemTime`), forme textuelle RFC 3339. Elle ne sert jamais
  à ordonner ni à mesurer une durée, et n'est jamais lue dans une frame. Ce que les types de
  temps signifient dans une frame (pas fixe, interpolation, pause) : `frame.md`.
- **Temps du film et de la vidéo** (seconde passe, DEC-181 ; détail et raisons : §3.13).
  `Rate` est une **cadence rationnelle**, numérateur et dénominateur entiers
  (`24000/1001`, `120/1`), toujours rangée sous sa forme réduite ; `RationalTime` est un
  instant ou une durée comptée en images d'une cadence (un entier et une `Rate`) ;
  `Timecode` est un code temporel heures, minutes, secondes, images, **avec ou sans images
  sautées** ; `WallTime` est une lecture de l'**horloge murale**, prise au même instant que
  l'horloge monotone, à côté de `Nanos`, qui reste le temps du moteur. Aucun de ces types
  n'accumule de flottant.
- **Couleur et lumière déclarables** (seconde passe, DEC-181 ; §3.13). `ColorSpace` nomme un
  espace colorimétrique (une étiquette, sans calcul : les conversions sont à `t3dd_math`,
  P3c) ; `PhotometricUnit` nomme une unité de lumière (lumen, candela, lux, nit,
  exposition). La réflexion de `ecs.md` les porte sur un champ, comme elle porte déjà une
  unité et des bornes.
- **Réservés, sans code en P1** (seconde passe) : `CompactHandle`, un handle de 32 bits pour
  les tables chaudes, n'entre que si le banc de pool le justifie (T-CPU-11, DEC-154, §12) ;
  sa forme textuelle reprend `17v3`, sans casser celle de `RawHandle`. **`AssetId` n'est plus seulement réservé** (accord avec `ecs.md`, seconde passe) : l'identité
  d'un asset indépendante de son chemin (T-IO-3, DEC-145) est un identifiant de 128 bits
  (`AssetId(u128)`, forme textuelle de 32 chiffres hexadécimaux minuscules) qui vit **ici**, dans
  `t3dd_base`, parce que l'outil (`t3dd_project`), la scène et les assets de P4 le nomment sans
  dépendre de l'ECS ; `t3dd_ecs::identity` le réexporte et garde `AssetRef` et `AssetHandle`. Sa
  création (128 bits tirés au hasard, collision testée) est à l'outil et à P4 ; où il s'écrit (fichier
  d'accompagnement ou index central) se tranche avec l'architecte de P4 (§3.15).
- **Erreurs** (accord avec `commandes.md` §3.5.3). `ErrorCode` : un `&'static str` stable,
  `domaine.raison` en `snake_case` (`memory.pool_full`) ; les codes généraux sont dans le
  domaine `command` (`command.not_found`…), possédés par `t3dd_command`. La liste des codes
  d'un domaine est **fermée et versionnée** : déclarée avec les commandes du module
  (`errors(...)`), vérifiée au gel du registre. `t3dd_base` fournit le type et le test de
  grammaire. Les fonctions chaudes rendent de petites énumérations
  `Copy` qui donnent leur `ErrorCode` sans allocation (`fn code(&self) -> ErrorCode`).
  **L'erreur du moteur** (amendement 2, qui remplace la première forme : elle nommait un
  `FieldPath` que `t3dd_base` ne peut pas voir, un `ErrorDetails` défini nulle part, et logeait
  des textes statiques dans des valeurs de 8 octets). `EngineError` porte l'enveloppe de
  `commandes.md` (`{code, message, hint?, field?, hint_command?, retryable, details}`) en
  **quatre champs** : `{ code, message, field, retryable }`. Les trois autres parties de
  l'enveloppe sont **tirées du message**, sans place de plus :
  - **le gabarit** (`MessageTemplate`, un `static` que crée la macro `message!`) porte le
    texte, **le nom de chacune de ses valeurs**, et, s'il y en a, la phrase d'aide (`hint`) et
    la commande à appeler (`hint_command`), toutes deux statiques ;
  - **`details`** est l'objet des valeurs nommées du message : un gabarit
    `"input queue full; retry in {retry_after_ms} ms"` donne `details.retry_after_ms`. Les clés
    sont statiques (les noms du gabarit), les valeurs sont dans les arguments encodés ; aucun
    `ErrorDetails` à part ;
  - **`field`** est un `FieldPath` (ci-dessous), vide quand l'erreur ne vise pas un champ.

  `ErrorMessage` a deux formes : `Encoded { template, args }`, sans allocation, qui peut naître
  partout, la frame comprise ; `Built(Box<BuiltMessage>)`, **hors de la frame seulement**, pour
  un texte déjà construit (une erreur d'entrée-sortie et son chemin, la sortie d'un outil) et
  des détails que la porte des commandes calcule (les noms proches d'une commande inconnue) ;
  `BuiltMessage` garde son gabarit pour l'aide et la commande à appeler. Les tests de zéro
  allocation de la frame (§12) attrapent un `Built` qui y naîtrait. Le formatage se fait à la
  lecture, par la surface qui rend l'enveloppe ou par le lecteur du journal.

  **Les arguments encodés**, une forme pour le journal et pour les messages. Chaque valeur est
  rangée dans des **places de 8 octets**, et **chaque place a une étiquette de 4 bits**, toutes
  rassemblées dans un mot à part : le tampon se lit seul, sans le gabarit. Étiquettes : place
  vide, entier sans signe, entier signé, réel (`f64`), booléen, handle (`17v3`), nom interné
  (le nombre de `NameId` ; son texte vient du lecteur, qui le demande à `t3dd_collections` par
  un objet de recherche que la surface lui passe), identifiant de 128 bits (`StableId`,
  `AssetId` : deux places), durée, instant, pas (`TickIndex`), texte, suite d'une valeur. **Un
  texte est toujours copié** : son premier octet dit sa longueur, ses octets suivent dans les
  places suivantes, marquées « suite » ; trop long, il est coupé à une limite de caractère et
  une marque « tronqué » le dit. Un texte statique (`&'static str`, un `ErrorCode`, un nom de
  module) se copie de même : il n'y a **aucune référence** dans les arguments, donc rien à
  reconstruire depuis des mots, et aucun `unsafe` (`u64::from_le_bytes` et
  `str::from_utf8`). Deux capacités, une seule écriture et une seule lecture (`ArgWriter`, sur
  une tranche, et `ArgsView`, non génériques) :

  | Type | Places | Taille | Texte le plus long | Pour |
  |------|-------:|-------:|-------------------:|------|
  | `EncodedArgs` | 12 | 104 octets (un mot d'étiquettes, 96 octets de places) | 95 octets | un enregistrement du journal (§3.5) |
  | `MessageArgs` | 6 | 52 octets (un mot de 32 bits d'étiquettes, 48 octets de places) | 47 octets | une erreur |

  Un type qui veut entrer dans des arguments implémente le trait `EncodeArg` de `t3dd_base` dans
  sa crate (`NameId` dans `t3dd_collections`, `EntityHandle` dans `t3dd_ecs`). **Les noms d'un
  gabarit sont vérifiés à la compilation** : `message!` pose une assertion constante (une
  fonction `const` qui lit le texte) qui refuse un nom de valeur absent du texte ou une marque
  `{nom}` sans valeur ; `journal!` vérifie de même que le nombre de `{}` égale le nombre de
  valeurs. Aucun coût à l'exécution.

  **Pourquoi la taille compte.** Une fonction qui rend `Result<_, EngineError>` porte la taille
  de l'erreur, et le lint `clippy::result_large_err`, que le workspace refuse comme tout
  avertissement, signale une erreur qui atteint le seuil (par défaut
  `large-error-threshold = 128` octets : https://doc.rust-lang.org/clippy/lint_configuration.html, lu le
  2026-11-19). `EngineError` tient en **120 octets au plus** : code 16, message 64 (la forme
  `Built` loge à côté de la référence du gabarit, dont la valeur nulle impossible sert de
  marque), chemin 32, drapeau 1, arrondi à 8. Un test le vérifie
  (`engine_error_fits_under_the_large_error_threshold`, §12) ; si une cible le dépassait, les
  places du message passent de 6 à 5, jamais l'erreur dans une boîte.

  **Le chemin d'un champ** (`FieldPath`, amendement 2 : il était défini dans `t3dd_reflect`,
  au-dessus de `t3dd_base`, qui ne pouvait pas le nommer). Il vit **ici**, et `t3dd_reflect` le
  réexporte. C'est une suite de **rangs** : 32 octets, un octet de longueur (le bit de poids fort
  dit « tronqué ») et `FIELD_PATH_BYTES` = 31 octets de rangs écrits en **entiers de longueur
  variable** (7 bits par octet, un rang sous 128 tient en un octet, tout `u32` en cinq).
  Capacité : **au moins 6 pas de rang quelconque, jusqu'à 31 pas de rang sous 128**. Les octets
  inutilisés valent toujours zéro, donc l'égalité et le hachage dérivés sont justes. `t3dd_base`
  ne connaît que des rangs (`push`, `pop`, `steps`, et une forme textuelle en rangs, `#2/0/5`,
  pour le journal) ; **leur sens est à la réflexion** (`ecs.md` §3.14) : rang de champ d'une
  structure ou d'un n-uplet, indice d'un élément de liste, et pour une énumération à données,
  le rang de la variante puis celui du champ ; `Option` ne prend pas de pas. La réflexion rend
  la forme en noms (`/spawn/count`) quand elle connaît le type de départ. `FIELD_PATH_BYTES`
  est une **constante nommée** de la catégorie « invariant de structure » de la règle n°4, pas
  un réglage ni une règle lue sur la machine (DEC-105 porte sur la machine ; ceci est la taille
  d'un type, fixée à la compilation, que portent l'erreur, chaque liaison d'interface et chaque
  pas d'édition de la scène). Ce qu'elle laisse dehors est dit et vérifié : un type déclaré dont
  le chemin le plus long vers un champ, sans récursion et en comptant 5 octets par indice de
  liste, dépasse 31 octets est refusé par un test de déclaration de la réflexion
  (`declared_types_fit_field_paths`, `ecs.md`), qui nomme le type et le chemin ; un chemin plus
  long, possible seulement dans un type récursif, est refusé là où il faudrait le construire
  (`FieldPath::push` rend une erreur, la réflexion `ReflectError::PathTooLong`), et un message
  d'erreur le montre tronqué.

### 3.4 `t3dd_collections` : tables, noms, files, anneaux, petits conteneurs

- **`FastMap<K, V>`, `FastSet<K>`** : hashbrown 0.17, hachage **`rustc-hash`**
  (`FxBuildHasher`, version 2.1.3) par défaut, retenu par la règle de Q-F1 (§12) : le plus
  rapide hors du bruit en recherche. Face à `foldhash` (le hachage par défaut de hashbrown), il
  est plus rapide hors du bruit sur 5 des 8 recherches mesurées (clés de 32 octets, réussies et
  ratées, à 1 024 et à 1 048 576 clés : 1,30 à 1,75 fois ; clés `u64` ratées à 1 024 : 1,55
  fois), dans le bruit sur les 3 autres, jamais plus lent ; les deux battent la table de la
  bibliothèque standard (SipHash) de 1,7 à 6,9 fois. Machine chargée (§12), un seul thread.
  Acceptent une arène.
- **`SeededMap<K, V>`, `SeededSet<K>`** : la même table avec une graine, pour les seules tables
  dont les clés viennent **de l'extérieur du processus** (textes d'une requête MCP ou UTCP, noms
  lus dans un fichier de projet ou de scène, et la table d'internement des noms). `rustc-hash`
  n'a pas de graine : des clés choisies pour se heurter peuvent ralentir une table jusqu'à la
  rendre linéaire. **Ce qu'une graine protège, et ce qu'elle ne protège pas.** `foldhash` se dit
  lui-même « minimalement résistant » et écrit qu'il « ne prétend pas résister à un attaquant
  interactif » (README de `foldhash` 0.2.0, « HashDoS resistance ») ; et par hashbrown
  (`default-hasher`, sans l'option `std` de `foldhash`) sa graine ne vient que des adresses du
  processus (`foldhash` 0.2.0, `src/seed.rs`, `generate_global_seed`). D'où deux degrés :
  - `SeededHash` : `foldhash` (`fast::SeedableRandomState::with_seed`, `SharedSeed::from_u64`)
    avec une graine **tirée de l'entropie du système** par la façade au démarrage (`getrandom`,
    déjà dépendance de `t3dd_engine`, §3.3) et passée à `t3dd_collections` ; pour les fichiers
    et les requêtes d'outils locaux ;
  - **SipHash** de la bibliothèque standard (`std::collections::hash_map::RandomState`, graine
    tirée du système à chaque table) pour une table exposée à un attaquant qui peut essayer
    et mesurer : les requêtes reçues du réseau quand `link` écoute au-delà de la machine
    (`commandes.md`). Son coût est mesuré : 1,7 à 6,9 fois celui des deux autres (Q-F1, §12) ;
    ces tables sont hors de toute frame.
  Le coût de `foldhash` avec une graine explicite n'est pas mesuré à part : seule la source de
  la graine change, le calcul est celui que Q-F1 a mesuré ; c'est une supposition, dite. La
  graine s'installe une fois, à l'étape 1 du démarrage (`install_hash_seed`, §3.7, §4), avant
  tout `declare` ; aucune table à graine n'est créée avant dans cet ordre. DEC-102 : chacune sert là où elle est la meilleure — la plus rapide partout
  où le moteur choisit ses clés (handles, `NameId`, identifiants), une graine là où un autre les
  choisit. `foldhash` est déjà tiré par hashbrown (option `default-hasher`) : aucun paquet de plus.
- **Noms internés.** `NameId(u32)`. Le texte d'un nom se lit **sans verrou** : un tableau en
  ajout seul (`boxcar`, sans `unsafe` de notre côté), dans une table de processus. L'internement
  (texte → identifiant) passe par une table fragmentée sous verrou lecteur-écrivain : il ne
  se fait qu'au chargement et au traitement d'une commande, jamais dans une frame (un test
  de C-2 le prouve : aucun internement dans la fenêtre). Le nombre de fragments est une
  règle, `name.intern_shards` (§9) : la puissance de deux au-dessus des unités de calcul que
  le processus a le droit d'utiliser, pour que deux chargeurs se rencontrent rarement. Un nom
  ne se libère jamais (INV-6 de la spec) ; sa longueur est bornée par `name.max_bytes` (§9).
  Comparaison : égalité d'entiers. Le texte d'un identifiant et l'identifiant d'un texte se
  lisent par la requête `name.get` (§9), sans rien interner.
- **Trois formes d'échange entre threads, toutes de capacité fixée à la création, sans
  nœud par message (EX-14)** :

  | Forme | Producteurs → lecteurs | Bibliothèque | Pleine | Usage |
  |-------|------------------------|--------------|--------|-------|
  | `BoundedQueue<T>` | plusieurs → un (ou plusieurs) | `crossbeam-queue` `ArrayQueue` | la poussée échoue ; l'appelant décide (`busy` pour les commandes) | file d'entrée et de sortie des commandes (`commandes.md` §5) |
  | `SpscRing<T>` | un → un | `rtrb` 0.4.1 | la poussée échoue, le producteur compte la perte | un anneau par thread écrivain du journal (§3.5) |
  | `SequencedRing<R>` | un écrivain → lecteurs sans nombre, **sans verrou**, depuis n'importe quel thread | écrit chez nous en Rust sûr : chaque emplacement est fait de mots atomiques et d'un numéro de séquence ; l'écrivain pose le numéro impair, écrit, pose le numéro pair ; un lecteur copie puis vérifie le numéro et recommence s'il a changé | le plus ancien est écrasé ; un lecteur en retard l'apprend par le numéro | historique du journal (`journal.read` après un numéro), anneaux d'événements de `commandes.md`, historique des modules |

  Un enregistrement de `SequencedRing` est de taille fixe et se convertit en mots
  (`[u64; N]`) : c'est ce qui rend la lecture concurrente sûre sans `unsafe`. **Il ne porte
  donc jamais de référence** (amendement 2) : une référence ne se reconstruit pas depuis des
  mots sans `unsafe`. Un texte s'y copie en octets ; un site du journal, un module, une
  commande s'y écrivent par leur **rang** dans une table en ajout seul ou fixée au démarrage
  (§3.5, §3.6).
  **Ordres mémoire** (la forme d'un verrou de séquence écrite avec des atomiques et des
  barrières, H.-J. Boehm, « Can Seqlocks Get Along With Programming Language Memory
  Models? », 2012, https://www.hpl.hp.com/techreports/2012/HPL-2012-68.pdf, lu le
  2026-11-17) :
  - l'écrivain pose le numéro impair (écriture relâchée), puis une **barrière « release »**
    (`fence(Release)`), puis écrit les N mots (écritures relâchées), puis pose le numéro pair
    par une **écriture « release »** ;
  - le lecteur lit le numéro par une **lecture « acquire »** (impair : il recommence), lit les
    N mots (lectures relâchées), puis une **barrière « acquire »** (`fence(Acquire)`), puis
    relit le numéro (lecture relâchée) : s'il a changé, la copie est jetée et il recommence.
  Sur ARM, la barrière de l'écrivain empêche qu'un mot soit vu écrit avant le numéro impair,
  celle du lecteur qu'un mot soit lu après la seconde lecture du numéro. Un test sous `loom`
  (§10, §12) explore les entrelacements d'un écrivain et de deux lecteurs sur un anneau de
  deux emplacements ; le test de lecteurs concurrents sur la machine ne suffit pas seul. Son
  coût d'écriture (N écritures atomiques relâchées, de simples écritures sur la machine de
  référence, deux du numéro et une barrière) se lit sur le banc annoncé `bench/journal` (§12).
- **Petits conteneurs** : `InlineVec<T, N>` (capacité fixe, jamais d'allocation,
  `arrayvec`) ; `BitSet` (mots de 64 bits, écrit chez nous en Rust sûr).
- **Empreinte de contenu.** `ContentHash([u8; 32])`, BLAKE3, stable d'une machine à l'autre,
  calculable **par morceaux** sans allocation (`ContentHasher` : `update` puis `finish`, pour
  dériver une identité d'une chaîne d'identifiants, `scene.md`) :
  elle sert l'empreinte du catalogue des commandes (`commandes.md`), puis le document de
  scène et les assets. La dépendance entre avec ce premier utilisateur, contrôlée ici (§10).

### 3.5 `t3dd_journal` : le journal du moteur, sans allocation ni dispute

« Journal du moteur » (`journal.*`) : ce que le moteur dit de lui-même. Le journal **de
session** des commandes appliquées est celui de `commandes.md` §3.8.2 ; ils ne se
confondent pas.

État de l'art retenu : le formatage différé, côté lecteur (`defmt` pour Rust embarqué :
https://defmt.ferrous-systems.com/print ; Quill en C++ :
https://quillcpp.readthedocs.io/en/latest/index.html ; lus le 2026-11-17). Le thread qui
écrit ne formate rien.

- Un **site** de journal est statique : niveau, canal, texte de format, fichier, ligne ; la
  macro `journal!` le crée une fois par endroit du code. Il porte aussi **son rang dans la
  table des sites**, une valeur atomique à zéro tant qu'il n'en a pas (amendement 2). Le rang
  est donné **par le service, au premier rangement d'un de ses enregistrements dans
  l'historique** : le service est le seul écrivain de l'historique, il lit le rang, et s'il vaut
  zéro, il ajoute le site à la table (un tableau en ajout seul, `boxcar`, lu sans verrou) et
  pose le rang. Aucune inscription au `declare` n'est nécessaire (elle ne pourrait pas voir les
  sites créés par la macro), aucun registre à l'édition de liens, rien sur le chemin de
  l'écrivain. Un lecteur de l'historique retrouve le site par son rang ; un rang qu'il ne
  trouverait pas (impossible : l'ajout précède l'écriture « release » du numéro de
  l'enregistrement) se lirait « site inconnu », jamais une erreur de mémoire.
- **Un enregistrement écarté par le niveau** coûte une lecture atomique relâchée (le niveau
  effectif du canal, un octet dans le tableau des niveaux) et un branchement. Le tableau est
  alloué **une fois, au gel des registres**, à la taille exacte du nombre de canaux déclarés
  par le socle et les modules présents (éteints compris) : aucun nombre maximal de canaux.
  Avant le gel, un site écrit au niveau par défaut de son canal. Les arguments ne
  sont **pas évalués** : la macro les place dans la branche prise.
- **Un enregistrement retenu** fait 128 octets, **une taille fixée par son format** : un
  en-tête de 24 octets (instant `Nanos`, site, thread, marques) et 104 octets
  d'arguments encodés par `EncodedArgs` (§3.3) — **12 places** de 8 octets et leurs étiquettes
  (amendement 2 : la première forme annonçait 13 valeurs, sans place pour leurs étiquettes) :
  12 valeurs (entiers, flottants, booléens, handles, `NameId`, durées, instants), ou un texte
  de 95 octets au plus, copié jusqu'à la place restante et marqué tronqué ; un texte statique
  se copie comme les autres. **Deux formes du même enregistrement** : dans l'anneau de
  l'écrivain (`SpscRing`, qui garde des valeurs Rust), l'en-tête porte la référence du site
  (`&'static`, 8 octets), le numéro du thread (4) et les marques (4) ; dans l'**historique**
  (`SequencedRing`, en mots), le service le range en 16 mots : l'instant, le rang du site et le
  thread, les marques, le mot des étiquettes, puis les 12 places. La conversion se fait chez le
  service, jamais chez l'écrivain. 128 est aussi un
  multiple de toute ligne de cache connue : sur une ligne de 64 octets, un enregistrement en
  occupe exactement deux ; sur la machine de mesure (128 octets), une ; jamais deux
  enregistrements ne partagent une ligne. Il part dans **l'anneau du thread qui
  écrit** (`SpscRing`, un seul producteur, un seul lecteur) : un accès à une donnée locale
  au thread pour trouver son anneau, l'encodage, une écriture « release » qui le publie.
  Aucune ligne de cache n'est partagée entre deux écrivains, aucune boucle de
  compare-et-échange. Plein, l'anneau **perd l'enregistrement nouveau** et compte la perte,
  par niveau, sans jamais bloquer.
- **L'instant d'un enregistrement vient de `MonotonicClock`** (amendement 3, DEC-228). Le
  service **fusionne les anneaux de tous les fils par instant** (ci-dessous), et un lecteur trie
  et filtre l'historique par instant : c'est une comparaison entre fils, la seule que l'horloge
  rapide ne tient pas. La première forme du design faisait lire `quanta` à l'écrivain, à chaque
  enregistrement retenu : **c'était le cas signalé par l'amendement**, une lecture rapide dans un
  chemin chaud dont le résultat se compare entre fils ; avec elle, deux enregistrements écrits par
  deux fils, le second après avoir vu le premier, pouvaient sortir dans le mauvais ordre, à
  jusqu'à 959 ns d'écart (essai de DEC-228). **Coût** : environ **17 ns** par écriture retenue au
  lieu de **1,3 ns** (17,28 contre 1,29 ns sur la machine de mesure, `prep-memoire` D1), soit
  environ 16 ns de plus, payées seulement par un enregistrement retenu : un enregistrement écarté
  par le niveau ne lit pas l'horloge (la lecture est dans la branche prise, comme les arguments).
  Pour mémoire, l'écriture retenue mesurée sans horloge par `prep-memoire` G coûtait de 15,6 à
  43,8 ns en médiane ; `bench/journal` (L9) publie le coût avec l'horloge, et ses seuils (§12)
  s'y lisent. Un ordre faux dans le journal n'est pas un prix acceptable : il trompe celui qui
  lit une course entre deux fils, précisément le cas où l'on ouvre le journal. **D'où vient
  l'horloge** : le journal garde une `MonotonicClock` (une valeur `Copy`, dans un `OnceLock`, lue
  par un chargement atomique), que la façade lui donne à la première étape du démarrage
  (`set_clock`, §3.7), avant tout fil du moteur ; ses `Nanos` ont ainsi la même origine que ceux
  du reste du moteur. Un enregistrement écrit avant (un test, un outil sans façade) fait démarrer
  au journal sa propre horloge ; un `set_clock` venu ensuite est refusé
  (`journal.clock_already_set`) et le dit, sans changer l'origine des enregistrements déjà écrits.
- **Pourquoi pas une seule file partagée.** Une file à plusieurs producteurs fait, à chaque
  écriture, une opération atomique sur la même ligne de cache que tous les autres
  écrivains ; écraser le plus ancien y est une boucle « retirer puis pousser ». Avec 8 à 12
  workers qui écrivent dans la même frame, c'est un point de dispute sur le chemin chaud.
  L'anneau par thread n'en a aucun ; il coûte une donnée locale au thread et une fusion par
  instant à la lecture. Le banc préparatoire `prep-memoire`, partie G (pure bibliothèque :
  `rtrb` face à `crossbeam-queue`), a été mesuré (Q-G1, §12) : la file unique n'aurait été
  retenue que si elle était plus rapide que l'anneau par thread au-delà du bruit, par
  écriture, à 8 et 12 écrivains simultanés (DEC-130 ; la règle disait d'abord « à 10 % près »). **Verdict : dans le bruit au sens de DEC-103** (seuils du bruit de 926
  et 662 ns : la file partagée disperse énormément, écarts interquartiles de 463 et 331 ns,
  sur une machine chargée) ; **repli de la règle : l'anneau par thread**. Le chiffre ne
  tranche donc rien ; le repli, si. Pour information seulement, enregistrements de 128 octets,
  écrivains à pleine vitesse : médianes de 43,8 ns par écriture pour l'anneau contre 458 ns
  pour la file à 8 écrivains, 15,6 contre 378 ns à 12 (21 fenêtres d'une seconde), et les
  quartiles ne se recouvrent pas (le premier quartile de la file, 237 et 201 ns, reste
  au-dessus du troisième de l'anneau, 45,8 et 16,9 ns) ; au 99e centile d'une écriture seule,
  0,33 contre 20,9 µs à 8, 0,29 contre 45,8 µs à 12. Mais les deux ne font pas le même
  travail : l'anneau **perd** une part médiane de 16 % des enregistrements à 8 écrivains et de
  53 % à 12 (des écrivains qui ne font qu'écrire dépassent un lecteur seul, qui lit 101 et
  113 millions d'enregistrements par seconde), la file partagée 0,05 % et 0 %, parce que ses
  écrivains, ralentis par la dispute, ne vont pas plus vite que son lecteur (7 et 8 millions
  par seconde). Le rapport des médianes surestime donc l'avantage de l'anneau à charge égale.
  Le journal le sait : un anneau plein perd l'enregistrement nouveau et compte la perte ; le
  banc annoncé `bench/journal` mesurera les écritures à un débit que le lecteur suit (§12).
- **Inscription d'un thread, sans plafond fixe** (DEC-105). L'ordonnanceur inscrit chaque
  worker et chaque thread dédié à sa création (`register_current_thread`, hors de toute
  frame) : son anneau est créé là, jamais pendant une frame. Un autre thread (outil, thread
  d'une bibliothèque) reçoit le sien à sa **première écriture** ; un thread qui n'écrit
  jamais n'a pas d'anneau. La liste des anneaux est un tableau en ajout seul (`boxcar`), lu
  sans verrou par le service ; un anneau dont le thread s'est terminé est rendu au premier
  vidage qui le trouve vide, et sa place resservira. **Il n'y a pas de nombre maximal
  d'écrivains** : il suit les participants de l'ordonnanceur et ses threads dédiés.
  *Dans la première et la seconde passe*, un réglage le plafonnait à 64 : le 65ᵉ thread
  recevait une erreur à son inscription et tout ce qu'il écrivait était perdu, sans trou
  signalé. C'était un défaut ; il est retiré.
- **Taille des anneaux, par règle** (DEC-105). Un anneau de worker ou de thread dédié reçoit
  `journal.thread_ring_records` enregistrements (défaut : 1 024, soit 128 Kio) ; un autre
  thread, `journal.other_thread_ring_records` (défaut : 256). Le total des anneaux est borné
  par `journal.rings_max_bytes`, dont le défaut est une règle : **0,1 % de la mémoire que le
  processus a le droit d'utiliser (`memory.allowed_bytes`, §6.3), entre 1 Mio et 256 Mio**.
  Quand une inscription dépasserait ce budget, l'anneau du nouveau thread est réduit, jusqu'à
  `journal.min_ring_records` (défaut : 64), et le journal le dit. Quand la mémoire permise
  change en marche, le budget suit pour les anneaux créés ensuite ; un anneau existant ne
  rétrécit jamais (ce serait perdre ce qu'il contient). Exemples : 2 cœurs et 4 Gio → 3 anneaux de 128 Kio,
  budget 4 Mio ; 256 threads et 512 Gio → 32 Mio d'anneaux, budget 256 Mio ; la machine de
  référence (12 cœurs, 96 Gio) → environ 1,6 Mio.
- **Vidage, sans réveil inutile et sans minuteur** (tour d'accord final, point 4). Tant
  qu'un lot est en vol, le conducteur de `frame.md` regarde, à chaque point de service, si
  un anneau est non vide (une lecture atomique par anneau) et ne poste le vidage que s'il y a
  quelque chose : une **tâche à charge fixe de la bande `Service`**, hors du lot de service et
  sans monde (`frame.md` §3.8, `ordonnanceur.md` §3.12 ; passe de cohérence du 2026-11-19 : la
  première écriture la mettait dans le lot, qui part en bande `Frame`). Le conducteur **dort entre chaque pas**
  (`frame.md` §3.10) : la condition du réveil par l'écrivain n'est donc pas « le conducteur
  dort », qui réveillerait jusqu'à une fois par pas et par thread, mais **« la boucle est au
  repos »** (plus aucun lot en vol). Le conducteur pose une valeur atomique **« réveil
  armé »** quand il entre au repos, et la retire quand il relance un lot. L'écrivain :
  - lit « réveil armé ? » (une lecture atomique relâchée) ; **non armé** — c'est le cas
    pendant tout le jeu —, il écrit et s'arrête là ;
  - armé, et seulement si son anneau était vide avant l'écriture (une seconde lecture), il
    retire l'armement par un échange atomique (un seul écrivain gagne) et réveille le
    conducteur par le **`std::task::Waker`** que le journal garde (sans verrou ni
    allocation : `wake_by_ref`).

  **Coût** : pendant le jeu, une lecture atomique relâchée de plus par écriture retenue, et
  jamais un réveil ; au repos, un réveil au plus par passage au repos, quel que soit le
  nombre d'écrivains ; un journal vide ne réveille rien : **zéro réveil par seconde au
  repos**. **Ce qui porte le réveil à la couche 0** : le journal (couche 0) ne dépend pas de
  `t3dd_frame`. Il garde lui-même la valeur « réveil armé » (une valeur atomique alignée, à
  lui) et un `std::task::Waker`, type de la bibliothèque standard, posé par chaque hôte qui se lance et retiré à son arrêt (amendement 25 point 205) ; la première fois au démarrage
  par la façade (`hold_idle_waker` à la première étape, puis `IdleWakerHold::set_waker`), qui le construit depuis le `WakeHandle` de `frame.md`. Le
  conducteur arme et désarme par les crochets de service que la façade implémente
  (`ServiceHooks`, §3.7, étape 8), qui appellent `arm_idle_wake` et `disarm_idle_wake` du
  journal. Le service fusionne
  les anneaux par instant dans l'**historique**, un `SequencedRing` où chaque enregistrement
  reçoit un numéro croissant **quand le service le range** : `journal.read` lit après un
  numéro, depuis n'importe quel thread, sans verrou partagé avec la frame.
- **Le sujet `journal.record`** (`commandes.md`) : un crochet **appelé par le service**,
  après qu'il a numéroté et rangé un enregistrement, émet le sujet `journal.record` et, quand
  un anneau d'écrivain a perdu des enregistrements, un trou (combien, quel thread, quels
  niveaux). Il ne copie vers l'anneau d'événements que si un abonné existe (un compteur
  atomique, lu par le service, jamais par l'écrivain). Le coût est chez le service, jamais
  chez l'écrivain ; sans abonné, aucun.
- Le formatage se fait à la lecture. Le fichier du journal, s'il est demandé, s'écrit par
  le service, jamais par la frame.
- Les canaux se déclarent par module à l'étape `declare`, avec leur niveau par défaut
  (réglage). Le journal des bibliothèques tierces (`log`) s'y raccorde quand une dépendance
  l'émet (P2 : fenêtrage) ; ce raccord est un chemin froid.
- **Un sujet facultatif** (seconde passe, DEC-144, étude `etude-debug.md` §4 point 2). Un
  enregistrement peut nommer l'objet dont il parle et le pas où il est écrit :
  `journal!(warn, "ai", subject = entity, tick = tick, "target lost")`. Le sujet tient dans les
  arguments (un handle et un `TickIndex`, deux des douze places) et un bit
  des marques de l'en-tête dit qu'il est là : **le format garde ses 128 octets**, aucun
  enregistrement sans sujet ne change. Le visionneur du journal visuel (P8) et l'inspecteur
  (P3b) filtrent par sujet ; `journal.read` gagne le filtre `subject`. Test :
  `journal_subject_roundtrip` (§12).
- **Ses latences se publient par centile** (seconde passe, T-CPU-14, étude
  `etude-p1-socle-memoire.md` §2.7 et B4) : `bench/journal` mesure p50, p99 et p99,9 d'un appel
  retenu, de 1, 4 et 8 écrivains, avec un lecteur qui suit le débit, en plus de la mesure à
  saturation (§12). On compare la méthode à celle que publie Quill, jamais ses nanosecondes :
  le matériel diffère.

### 3.6 Les modules d'un projet : déclaration, annuaire, assemblage

**Le point dur : la façade ne dépend d'aucun module.** Mécanisme retenu : **c'est le jeu qui
dépend des modules qu'il choisit, et qui les passe à la façade.**

1. **Ce qu'est un module, par des données (EX-3, EX-12).** Une crate de module porte, dans
   son manifeste :

   ```toml
   [package.metadata.t3dd]
   chantier = "P3c"
   couche = 3
   design = "docs/design/ciel-et-atmosphere.md"
   kind = "module"                     # "socle" pour le socle, "tool" pour un outil
   public-deps = ["t3dd_math"]         # EX-2, contrôlé par crate-graph

   [package.metadata.t3dd.module]
   name = "sky"                        # identifiant stable ; c'est aussi le domaine de ses commandes
   extra-domains = []                  # facultatif : autres domaines possédés (un domaine, un seul module)
   hosts = ["game", "editor"]          # où il peut exister
   platforms = ["macos", "linux", "windows"]
   requires = ["renderer"]             # modules dont il a besoin : sous-ensemble de ses dépendances Cargo
   active-by-default = true            # dans un nouveau projet (DEC-101)
   initial-state = { development = "on", shipped = "on" }   # pris : allumé ou éteint, selon le profil de lancement
   default-only-in = "all"             # facultatif : marque à la prise, `all`, `test` ou `development` (§3.2 ; `link` : `test`)
   switch-scope = "admin"              # facultatif : l'allumer ou l'éteindre exige la portée `admin` (`link` le déclare, commandes.md)
   provides = ["ScatteringSky"]        # types de composants qu'une scène peut nommer de lui (§3.10)
   needs = []                          # facultatif, seconde passe (DEC-142) : faits sans lesquels il est bloqué (§3.2)
   reloadable = false                  # facultatif, troisième passe (DEC-203, T-JEU-6) : son code peut-il être rechargé sur le poste (§3.16)
   ```

2. **Ce que choisit un projet, par des données.** Le manifeste du jeu : ses dépendances
   Cargo vers les crates de module **sont** le choix, sans seconde liste. Ajouter ou retirer
   un module se fait par commande (`project.module.add`, `project.module.remove`), qui édite
   le manifeste et régénère la liste. Dans l'éditeur, c'est **une fenêtre qui liste les
   modules avec un interrupteur chacun** (DEC-110) : derrière elle, ces mêmes commandes et
   cette même liste générée ; le moteur ne se recompile pas, seul le jeu se relie (exigence
   pour `editeur.md`, §9 « Dans l'éditeur »).
3. **La liste que la façade reçoit.** `project.module.generate` lit `cargo metadata` du jeu,
   **pour sa cible et ses options**, trouve les crates `kind = "module"` de son graphe résolu,
   les ordonne (§3.7) et écrit un fichier Rust **versionné** dans le jeu
   (`src/engine_modules.rs`) qui contient trois données constantes : la liste des modules
   présents (`PresentModule`), dans l'ordre du tri, **l'annuaire** des modules du moteur
   (ci-dessous), et la **marque de construction** (ci-dessous). `project.module.check` refuse
   un fichier qui ne correspond plus au graphe. Aucun script de build (DEC-094), aucune
   inscription avant `main`.

   **La marque de construction lie le binaire aux options vérifiées.** Le fichier généré
   porte un texte constant, préfixé d'une marque de format (`t3dd.build_mark.v1`), qui dit :
   les noms des modules présents, l'état des options `t3dd-development` et `t3dd-test`
   (donc la sortie, développement, « test » ou « production », et la présence des textes
   des commandes, §3.2), l'état des options du multijoueur des crates du socle
   (`rollback`, `paired-tracks`, `replication` : DEC-136, §3.12 ; absentes d'un jeu solo), le système et
   l'architecture visés, et l'empreinte (`ContentHash`) du graphe résolu que
   `project.module.generate` a lu pour ces options. Les entrées propres à une option sont
   écrites sous leur `#[cfg(feature = …)]`, si bien que le texte compilé est celui des
   options réelles du build. La façade lit ce texte au démarrage (`engine.info` le rend), il
   est donc atteint et gardé par l'édition de liens. `project.module.check_presence` ouvre le
   **binaire livré** comme un fichier (lecture d'octets, sans l'exécuter), y trouve la marque,
   recalcule le graphe résolu avec `cargo metadata` pour les options et la cible qu'elle
   nomme, et refuse si l'empreinte diffère ou si un module de la marque manque au graphe (ou
   l'inverse).
4. **La façade** prend ces deux données :
   `EngineBuilder::new(host, profile).modules(engine_modules::PRESENT, engine_modules::DIRECTORY, engine_modules::MARK)`.
   Elle ne dépend que du socle ; elle passe l'annuaire au registre de commandes. Un module
   que le jeu ne nomme pas n'est dans aucun graphe de compilation du jeu : il n'est ni
   compilé, ni lié, ni chargé.
5. **Le nouveau projet.** `project.create` écrit un manifeste dont les dépendances sont les
   modules `active-by-default` pour son hôte et sa plateforme ; l'auteur retire. Depuis la
   seconde passe (DEC-145), il **prépare aussi le travail en équipe** : fichiers ignorés,
   attributs de git, fichiers lourds dans Git LFS, pilote de fusion des scènes (§3.15) ;
   `project.vcs.generate` le refait sur un projet existant, le réglage `project.vcs.prepare` le
   coupe.

**Quel programme génère et vérifie la liste.** L'outil `t3dd` (`commandes.md` §3.1), par ses
commandes `project.module.*`, parce qu'un vrai jeu vit hors du dépôt du moteur et n'a pas
`cargo xtask`. L'outil existe dès P1 (`t3dd_cli`, `commandes.md`) : en P1 il sert
l'exemple `p1-simulation`, et `tools/check.sh` lance `t3dd project.module.check` et
`t3dd project.module.check_presence` sur lui (étape ajoutée par le lot d'outillage LT, §14) ; en P7, la commande de build d'un jeu
(`application-native.md`) appelle la vérification avant chaque build. La logique de ces
commandes vit dans une crate d'outil, `t3dd_project` (couche 5, `kind = "tool"`, jamais dans
un hôte), que ce design demande (§3.1) et que l'outil `t3dd` lie. `cargo xtask` ne garde que
`dev.*`.

**Une dépendance de module ajoutée à la main, sans régénérer la liste** : le module est
compilé, mais aucun code ne nomme son entrée ; il n'est donc jamais démarré, et son code,
jamais atteint, est retiré à l'édition de liens : rustc demande par défaut le retrait du code
mort (option `-C link-dead-code`, défaut « non » :
https://doc.rust-lang.org/rustc/codegen-options/index.html#link-dead-code, lu le
2026-11-17) `[à vérifier sur p1-simulation : le contrôle second par la table des symboles,
§12]`. Le temps de build est perdu, rien d'autre.
Qui le dit à l'auteur, et quand : `project.module.check`, avant chaque build lancé par
`t3dd` (P7) et à chaque `tools/check.sh` (P1, exemple), refuse avec le nom du module et la
commande qui régénère ; `project.module.suggest` le signale aussi. L'hôte en marche ne peut
pas le voir : il ne connaît que ce qu'on lui passe.

**L'annuaire des modules du moteur** (`commandes.md` §3.2 et §13). Pour répondre « module
absent » sans lier le module, tout exécutable porte l'annuaire de **tous** les modules du
moteur : `&'static [KnownModule]`, chaque entrée `{ name, extra_domains, hosts }` (les hôtes depuis DEC-136 : une scène chargée sur un serveur sait qu'un module de rendu y manque par construction, `scene.md` §3.18). C'est le **seul nom** de l'annuaire, dans tous les designs (pas de second type qui l'envelopperait). `KnownModule`, `HostSet`, `HostKind` et `HostProfile` sont des **formes de donnée sans comportement**, rangées dans `t3dd_base` à côté de `ModuleName` (passe de cohérence du 2026-11-19, §4) : `t3dd_command` et `t3dd_settings`, que `t3dd_module` nomme, les reçoivent ainsi sans dépendre de `t3dd_module` ni de la façade. C'est une **donnée**, pas une
dépendance : `project.module.export_catalog` la tire des métadonnées de toutes les crates
`kind = "module"` du dépôt du moteur dans un **catalogue des modules** versionné
(`t3dd.modules.v1`, qui porte aussi, pour les outils et la fenêtre des modules de
l'éditeur, la description du module — le champ `description` de son manifeste —,
`requires`, hôtes, plateformes, `provides`, `active-by-default` et son chantier), livré
avec l'outil ; `project.module.generate` en écrit la partie nécessaire (noms, domaines et hôtes) dans
la liste du jeu. Le socle ne dépend ainsi d'aucun module. Poids : de l'ordre de 3,5 Kio de
données constantes, estimé sur **environ 70 modules** (les tables du §3.2, modules réservés
compris) × une cinquantaine d'octets (40 pour l'entrée : le nom et la liste des domaines en plus
sont deux références de 16 octets, l'ensemble des hôtes un octet aligné ; plus une dizaine pour le
texte du nom) ; sous 4 Kio, mais sans grande marge, et l'annuaire grandit d'une entrée par module
nouveau. **Le test du lot L7 tranche** (`directory_bytes_reported` : somme des octets de
l'annuaire de `p1-simulation`, publiée au rapport de P1, puis en P7 par
`bench/build-application`) ; 4 Kio n'est pas une limite du moteur, c'est l'ordre de grandeur
annoncé. Au gel du registre, chaque domaine de commande doit
appartenir à un seul module de l'annuaire ou au socle, sinon le démarrage échoue.

**L'état des modules d'un hôte** (même entrée 7). Les modules présents forment une table
fixée au démarrage ; l'état de chacun (éteint, allumé, en transition) est un octet atomique
lisible sans verrou à chaque appel de commande. Chaque changement d'état et sa cause
(défaut du projet, profil de l'hôte, commande et son numéro d'invocation, besoin d'une
scène) entre dans l'historique des modules, un `SequencedRing` de
`module.history_records` enregistrements (§9) lu par `module.list_changes`, où un
enregistrement porte le **rang** du module dans la table des modules présents, jamais son nom
(amendement 2, §3.4), et émet
`module.started` ou `module.stopped`.

Contrôles ajoutés à `crate-graph` (amendement de `docs/design/workspace.md`, lot
d'outillage de P1, §14) :

| Contrôle | Refuse |
|----------|--------|
| socle → module | une crate `kind = "socle"` qui dépend d'une crate `kind = "module"` (la façade comprise) |
| `requires` | un module dont `requires` n'est pas inclus dans ses dépendances Cargo, ou qui nomme un module inconnu |
| `domains` | un domaine possédé par deux modules, ou par un module et le socle |
| `public-deps` | une dépendance publique déclarée qui n'est pas une dépendance (EX-2) |
| script de build | une de nos crates qui a un script de build sans clé `build-script = "<design>#<section>"` qui le justifie (DEC-094, « Reçu de P0 ») |
| hôtes | une crate `kind = "tool"`, ou un module d'hôte « éditeur », dans le graphe d'un jeu |
| marques `only_in` | dans un jeu du workspace (`p1-simulation`), un module marqué `development` requis par un module marqué `test` ou `all`, ou un module marqué `test` requis par un module marqué `all` (§3.2) ; hors du workspace, `project.module.check` fait le même contrôle |
| `default-only-in` | une valeur autre que `all`, `test` ou `development` |
| `needs` (seconde passe) | un fait qui n'a pas la grammaire d'un fait (`domaine.nom`, `reglages.md` §3.6) ; le registre, lui, refuse au démarrage un fait qu'aucun fournisseur ne déclare, en nommant le module |
| programme serveur (DEC-136, §3.12) | dans le graphe d'un programme construit pour l'hôte `server`, un module dont `hosts` ne nomme pas `server` (fenêtre, carte graphique, son, interface) |
| features propres à une plateforme (DEC-117) | une marque « propre à une plateforme » (`[package.metadata.t3dd.platform-features] <feature> = { platforms = ["macos"], design = "<design>#<section>" }`) qui nomme une feature inexistante, ou qui ne renvoie pas à la section du design qui la justifie (comme la clé `build-script`) ; la CI et `tools/check.sh` lisent cette marque pour n'activer la feature que sur ses plateformes, et construisent toute autre feature sur les trois systèmes. Aucune feature de ce design n'est propre à une plateforme (§10) |

Alternatives pesées : §11 (une feature Cargo par module sur la façade, l'inscription au
moment de l'édition de liens, les bibliothèques dynamiques, tout compiler et éteindre).

### 3.7 Démarrage, allumage, entretien, arrêt (EX-4, EX-9)

Un module a **six étapes**, les mêmes dans tous les scénarios ; `start` est coupé en deux,
`prepare` et `install`, pour qu'un module qui lit ses fichiers n'arrête jamais sa piste
(tour d'accord final, point 3 ; `frame.md` §3.8) :

| Étape | Ce qu'elle fait | Ce qu'elle a le droit de toucher | Où elle tourne | Budget |
|-------|-----------------|----------------------------------|----------------|--------|
| `declare` | dit, par données, ses commandes, ses réglages, ses étiquettes mémoire, ses canaux de journal, ses codes d'erreur, ses types de composants (réflexion) | **seulement sa propre valeur de déclarations**, rendue à la façade : ni le monde, ni l'ordonnanceur, ni fichier, ni état global. Pure : deux appels donnent la même chose | le thread de la façade, au démarrage | aucun (pure et brève) |
| `prepare` | tout ce qui est long et ne demande **pas** le monde : lire ses fichiers, décoder, allouer ses réserves, construire ses tables, lancer ses propres tâches de fond | lecture des registres **gelés** ; l'ordonnanceur pour ses propres tâches (`spawn_fixed`, `open_lane`, `arm_timer`) ; ses fichiers et ses I/O ; sa propre valeur préparée. **Jamais le monde**, jamais un registre en écriture | **tâche en boîte de la bande `Deferred`** de l'ordonnanceur (`spawn_boxed`, `ordonnanceur.md`), hors de tout lot de pas ; les modules d'un même rang en parallèle ; les pistes continuent pendant ce temps | pas de budget de pas ; le seuil d'avertissement `engine.module_prepare_warn_ms` signale une préparation lente au journal |
| `install` | met en place ce que `prepare` a préparé : ressources dans le monde, systèmes et nœuds à inscrire, ensembles de réglages publiés | sa valeur préparée (consommée) ; **sa propre** `StartOutput` ; le monde des pistes rentrées, par le `ServiceContext` | **nœud exclusif S3 (modules) du lot de service** (ci-dessous), après les `stop` | **une part du budget du lot de service** (`module.install_budget_fraction`, lu comme une fraction du lot et non du pas : `frame.md` §3.6, « Les budgets des nœuds sont des parts du budget du lot ») ; un dépassement est un défaut du module, journalisé avec sa durée |
| `trim` | rend ce qu'il garde en réserve, selon la portée demandée (§6.4) | **seulement ce qu'il possède** (`&mut self`) ; pas le monde : ce qu'un module garde dans le monde est vidé côté monde : ses magasins par les nœuds parallèles de S5 (`trim_nodes(world)` d'`ecs.md`, un par magasin), le reste du monde (ressources, voies, files) par `World::trim`, au début du nœud exclusif de S5 | **nœud exclusif de S5 (vidage des caches)**, qui a l'entrée du lot en `&mut` et appelle le `trim` des modules servis, module après module ; à côté, un nœud parallèle par magasin du monde | ce qui reste du budget du lot ; un `trim` inachevé le dit dans son `TrimReport` et reprend au service suivant |
| `settings_changed` | prend en compte un ensemble de réglages changé (`reglages.md` §3.10) | ce qu'il possède ; le monde par le `ServiceContext` | nœud exclusif S3, après les `install` | la même part du budget du lot |
| `stop` | rend tout ce que `prepare` et `install` ont pris | ce qu'il possède, le monde par le `ServiceContext` ; après `stop`, ses étiquettes mémoire valent zéro et il n'a aucun système ordonnancé (test, §12) | nœud exclusif S3, avant les `install` | la même part du budget du lot |

Ce qui est déclaré existe et se lit même quand le module est éteint (`commandes.md` §3.2).

**L'indicateur de présence de chaque module** (`ordonnanceur.md` `277d128`, §3.7). L'hôte
des modules (`t3dd_module`, possédé par la façade) crée, à l'étape `declare` de chaque module,
un `ModulePresence` à « absent » (`ModulePresence::new_absent()`, un type de `t3dd_tasks` qui
ne sait rien des modules), et le **garde toute la vie du moteur**, à côté de l'état du module.
Il le passe à chaque nœud du module par `NodeSpec::presence` quand les nœuds du module entrent
dans un graphe. Le nœud S3, et lui seul, le pose à « présent » (`set_present`) quand `install`
a réussi, et à « absent » (`set_absent`) au début de `stop`, avant que `stop` ne rende quoi que
ce soit. Tout nœud d'un module absent, de pas ou de service, a un plan nul et ne prend aucun
accès : le pas suivant ne joue jamais un nœud d'un module arrêté, même si le nouveau graphe n'a
pas pu s'installer. Un changement du jeu de modules attend que ses graphes soient compilés,
hors de la frame ; S3 n'arrête ou n'installe le module qu'à ce point de service.
`t3dd_module` dépend déjà de `t3dd_tasks` (§3.1) et `t3dd_tasks` ne dépend d'aucun module ni
de `t3dd_module` : aucune boucle.

**L'ordre, total et reproductible.** Le socle démarre dans l'ordre de ses couches, fixé par
le graphe des crates. Puis les modules présents : **rang** = longueur du plus long chemin
de `requires` jusqu'à lui ; ordre de démarrage = rang croissant, puis nom croissant. Jamais
l'ordre d'une table de hachage, jamais l'horloge. **L'arrêt suit l'ordre inverse de ce tri**
(rang décroissant, puis nom décroissant), le même à chaque lancement : un module s'arrête
toujours avant ceux qu'il requiert, qu'il peut donc utiliser jusqu'à son arrêt.

**Le démarrage en parallèle, sans verrou et sans dépendre de l'horloge.**

1. `declare` de chaque module présent rend une valeur privée (ci-dessous, étape 3 : dans
   l'ordre du tri, sans worker). La façade **fusionne** ces valeurs dans les registres **dans
   l'ordre du tri**, l'une après l'autre, puis **gèle** les registres de commandes et de
   réglages (`commandes.md` : gel avant la première frame). Un doublon (commande, domaine,
   code d'erreur, réglage) fait échouer le démarrage en nommant les deux modules.
2. Les modules d'un même rang font leur `prepare` **en parallèle**, en tâches de fond :
   chacun ne lit que les registres gelés et rend **sa propre** valeur préparée. Aucun ne
   voit celle d'un autre ; aucun registre n'est écrit, donc aucun verrou.
3. Quand tout le rang est préparé, les `install` passent **dans l'ordre du tri**, chacun un
   nœud exclusif du lot de service : chacun écrit sa `StartOutput`, que le lot applique
   aussitôt. Le résultat est le même d'un lancement à l'autre, quel que soit l'ordre des
   fins de `prepare`.
4. Une étape qui échoue : la valeur préparée ou la sortie est jetée ; les modules déjà
   installés (rangs inférieurs, et ceux du même rang déjà passés) s'arrêtent dans l'ordre
   inverse du tri ; l'erreur nomme le module et son code.

**Qui assemble ce que porte `StartOutput`** (tour d'accord final, point 1, tranché) : la
sortie d'un module porte ses déclarations de systèmes (`&'static SystemDecl`) et ses nœuds ;
`frame.md` fournit le **gabarit** du graphe d'un pas (frontière et horloge, lectures,
systèmes, plan d'application, magasins, entités et journal, réactions, publication,
bilan) ; `ecs.md` fournit les **nœuds de systèmes et d'application** ; `ordonnanceur.md`
**compile** le graphe et l'exécute. Ce socle ne fait que porter les déclarations de
`install` jusqu'à eux, dans l'ordre du tri ; l'installation d'un graphe recompilé est elle
aussi un travail du lot de service.

**L'ordre de démarrage du moteur entier** (accords avec `reglages.md` et `ordonnanceur.md`) :

1. La façade lance l'horloge monotone (`MonotonicClock::start`, §4 : l'origine de `Nanos`, sans
   étalonnage depuis l'amendement 3) et déclenche l'étalonnage du chronomètre d'un fil
   (`ThreadStopwatch::calibrate`, §4) : `quanta` s'y étalonne, une seule fois pour tout le
   processus (§3.3), avant tout thread du moteur ; elle passe l'horloge monotone au journal
   (`t3dd_journal::set_clock`, §3.5) ; elle
   tire aussi de l'entropie du système la graine des tables à graine (`install_hash_seed`, §3.4).
   `t3dd_alloc` lit **une fois** la page, la ligne de cache, la mémoire physique et la mémoire
   que le processus a le droit d'utiliser (`read_machine_memory_facts`, §6.3) ; la mémoire
   permise et la pression sont ensuite relues à l'intervalle de la pression (§6.4) ; `t3dd_topology` lit la topologie avec elles
   (`read_topology(line, page)`). Des faits fournis au lieu d'être lus
   (`setting.facts_override`, `--fact`, `reglages.md`) remplacent cette lecture : c'est le
   seul moyen de forcer une machine (tour d'accord final, point 7). Avec ces faits, la façade
   lit **une fois** les quatre dossiers de l'utilisateur que demande `reglages.md` (§3.6) :
   `os.user_config_dir`, `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir`, par
   la bibliothèque standard seule (variables d'environnement et dossier personnel, selon le
   système : table de `reglages.md` §3.6), sans `unsafe` ni dépendance ; un dossier que le
   système ne donne pas est un fait **absent**, jamais deviné.
2. La façade déclare l'ensemble `EngineCoreSettings` (domaines `memory`, `journal`, `name`,
   `id`, `module`, `engine` : au singulier, grammaire de `commandes.md` §9.3) pour les crates de couche 0,
   et, à côté, l'ensemble `CommandCoreSettings` : les réglages de `commandes.md` §9.4 des
   domaines `command`, `job`, `event`, `session`, `script`, `gesture`, `confirmation`,
   `history` et `persist`, pour `t3dd_command`, qui les reçoit en valeurs ordinaires
   (`CommandSettingsValues`, passée à `RegistryBuilder::new` à sa construction ; §9, « Les
   réglages de `t3dd_command` ») ; le journal et la mémoire tournent
   d'abord sur les **défauts déclarés** (et les règles `derived`).
3. `declare` de chaque module présent, dans l'ordre du tri : pur et bref, il n'a besoin
   d'aucun worker.
4. Le registre de réglages lit ses fichiers, résout, puis **se gèle**, avec celui des
   commandes (`commandes.md` : gel avant la première frame).
5. La façade crée l'**ordonnanceur** (`SchedulerConfig` résolu, `CpuTopology`), avant tout
   `prepare` ; il s'arrêtera en dernier.
6. La façade passe aux crates de couche 0 leurs valeurs résolues (des valeurs ordinaires,
   comme à chaque changement ensuite).
7. `prepare` des modules, rang par rang, en parallèle dans un rang (`spawn_boxed` et attente
   coopérative de la façade) ; puis `install` dans l'ordre du tri, dans un premier lot de
   service.
8. La façade crée le conducteur de `frame.md`, lui donne l'attente de l'hôte et implémente
   ses `ServiceHooks` ; la première frame part.

**Allumer et éteindre pendant le jeu.** `module.enable` lance `prepare` du module (et de ceux
qu'il requiert et qui sont éteints) en tâche de fond **dès qu'il est accepté** ; `install`
passe au nœud S3 du point de service qui suit la fin de `prepare`. `module.disable` refuse si un module
allumé le requiert (la réponse les nomme) ou, avec `cascade`, éteint aussi ceux-là, dans
l'ordre inverse du tri. Ce que « sans redémarrer » permet ou non pour un module donné : son
design le dit (brief, DEC-101) ; `module.enable` rend alors `unavailable` avec la raison.

**Le lot de service : où et quand tourne l'entretien des modules** (`frame.md` §3.8 ; tour
d'accord final, point 2, confirmé par écrit par `frame.md`). Le conducteur ne fait que
décider. Tout travail de service qui touche un monde ou un module — `install`, `trim`,
`settings_changed`, `stop`, commandes de portée globale, résolution des réglages, projection en
attente d'une scène, installation d'un graphe — tourne dans un **lot de service possédé**
(`run_graph_owned` de `ordonnanceur.md`), sur les workers de frame (bande `Frame`). Le vidage du
journal et la relecture de la topologie **n'y sont pas** : ce sont des tâches à charge fixe de la
bande `Service`, sans monde, que le conducteur poste à un cycle qui a lieu de toute façon
(`frame.md` §3.8, `ordonnanceur.md` §3.12 ; passe de cohérence du 2026-11-19). Le vidage des caches
(`trim`), lui, est dans le lot : c'est son nœud S5. Ses nœuds sont ceux que nomme `frame.md` (§3.8),
dans cet ordre :

| Nœud | Ce qui y tourne | Forme |
|------|-----------------|-------|
| S1 registre des réglages | l'unique écrivain du registre (`reglages.md`) : résolution, version | exclusif |
| S2 commandes globales | commandes de portée globale ; création et retrait des pistes | exclusif |
| S3 modules | `stop` des modules qui s'éteignent (ordre inverse du tri), puis `install` des modules préparés (ordre du tri), puis `settings_changed` des modules dont un ensemble a changé | exclusif, un `ServiceContext` par appel |
| S4 projection de scène | `apply_pending` de `t3dd_scene` (`scene.md`) | exclusif |
| S5 vidage des caches | les magasins du monde (`trim_nodes(world)` d'`ecs.md`), le reste du monde (`World::trim`), `trim` de chaque module servi (§6.4), `release_capacity` des emplacements de frame | d'abord un nœud parallèle par magasin, fabriqué par `trim_nodes(world)` (`ecs.md` §4, `frame.md` §3.8) ; puis un nœud **exclusif**, qui a l'entrée du lot en `&mut`, appelle `World::trim` pour ce qui n'est pas d'un magasin, puis vide les modules servis (`RunningModule::trim(&mut self, …)`) module après module (un nœud parallèle ne touche jamais l'entrée du lot, où vivent les modules servis : `ordonnanceur.md` §3.8) |
| S6 installation | le graphe recompilé de la piste | exclusif | **L'entrée possédée du lot**
contient les mondes des pistes rentrées et les `RunningModule` que la façade prête ; elle
revient au conducteur par le port de fin. Le **`ServiceContext`** est ce que reçoit un nœud
**exclusif** de ce lot : un accès `&mut` à cette entrée (le monde de chaque piste rentrée qu'il
touche, et le module visé).

| Étape | Acceptée | Exécutée |
|-------|----------|----------|
| `install` (allumage) | `module.enable` à la frontière de commandes d'un pas | au point de service qui suit la fin de `prepare`, entre deux pas |
| `stop` (extinction) | `module.disable` à la frontière | au point de service qui suit, entre le pas k et le pas k+1 |
| `trim` | `memory.trim`, ou la pression lue au point de service | au nœud S5 du lot de service qui suit ; les arènes, par leur worker |
| `settings_changed` | un réglage d'un ensemble du module a changé à une frontière | idem |
| `stop` à l'arrêt | `engine.stop` | quand tous les mondes sont rentrés, dans l'ordre inverse du tri, rang par rang |

Pendant un lot de service, la piste dont le monde est dans l'entrée ne lance pas de lot de
pas ; les autres pistes continuent ; le budget d'un nœud est une part du budget du lot, lui-même
une fraction du pas (`frame.md` §3.6), donc une piste n'attend jamais plus qu'une fraction de pas
par étape de module. `module.enable` et
`module.disable` rendent leur enveloppe quand `install` ou `stop` est fini ; si cela dure plus
que l'attente que l'appelant a demandée (ce qui arrive surtout pendant `prepare`), la réponse
est `pending` avec un numéro de travail (`commandes.md` §3.5.2), puis `module.started` ou
`module.stopped` quand elle finit.

**Ce que la façade fait, et ce qui revient à d'autres** (`commandes.md`, entrée 8) :

| Attendu | Ici | Ailleurs |
|---------|-----|----------|
| inscrire les commandes du socle puis de chaque module présent, dans l'ordre de démarrage | oui (étape 1 ci-dessus) | la forme de `add_set` : `commandes.md` |
| geler le registre avant la première frame | oui | — |
| fournir l'exécution des tâches de fond (`BackgroundRunner`) | la façade le branche | son exécution : `ordonnanceur.md` |
| démarrer `link` selon le profil de l'hôte | oui : l'état initial d'un module dépend du profil d'hôte (développement, jeu livré, sans fenêtre) et du réglage du module | ce que fait `link` : `commandes.md` |
| annoncer les capacités de l'hôte (`gpu`, `window`, `editor`…) | oui : déduites des modules présents et allumés et du type d'hôte | leur usage : `commandes.md` §3.13 |
| déclarer les commandes du socle (`journal.*`, `memory.*`, `error.*`, `name.*`, `engine.*`, `profiling.status`) | oui (§9) ; `module.*` sont déclarées par `t3dd_module` | celles de l'ECS, de la frame, des réglages, de la scène : leurs designs |

### 3.8 Le socle commun : chaque besoin a une place

| Besoin commun | Crate | Ce qui est établi ici |
|---------------|-------|------------------------|
| Maths : vecteurs, matrices, quaternions, positions du monde en `f64`, volumes englobants, rayons, courbes de couleur, suites à graine ; lots SIMD | `t3dd_math` | §3.11 ; dessous par la mesure |
| Handles générationnels, identifiants stables, temps, erreurs ; formes de donnée des modules (`ModuleName`, `KnownModule`, `HostSet`, `HostKind`, `HostProfile`) | `t3dd_base` | §3.3, §3.6, §4 |
| Journal du moteur | `t3dd_journal` | §3.5 (amende la ligne du brief qui le mettait dans `t3dd_base`) |
| Allocateur global, arènas de tâche, tampons de frame, pools, étiquettes mémoire, pression, vidage des caches, allocateur de comptage | `t3dd_alloc` | §6 |
| Hachage des tables, empreinte de contenu, noms internés, files bornées, anneaux (un producteur ; un écrivain et des lecteurs sans verrou), petits conteneurs, ensembles de bits | `t3dd_collections` | §3.4 — la ligne « à placer par `core.md` » du brief |
| Alignement sur la ligne de cache (128 octets ici) | `t3dd_alloc` (`CacheAligned<T>`) | §6.3 |
| Lecture de la machine : page, ligne de cache, mémoire physique et permise, pression ; niveaux de cœurs pour la topologie | `t3dd_alloc` pour la mémoire, la page, la ligne et la pression ; `t3dd_topology` pour les cœurs | par système, une bibliothèque à interface sûre ou un fichier du noyau lu par la bibliothèque standard (§6.3) ; `sysctl` est partagé avec `t3dd_topology` sur les systèmes d'Apple (amendement 2) |
| Descripteurs, état et cycle de vie des modules ; l'annuaire comme donnée (sa forme, `KnownModule`, est dans `t3dd_base`) | `t3dd_module` | §3.6, §3.7 |
| Zones et compteurs de profilage | `t3dd_profiling` | livré en P0 |
| Topologie du processeur, placement des threads | `t3dd_topology` | `ordonnanceur.md` |
| Cadence rationnelle, instant rationnel, code temporel, horloge murale ; étiquettes d'espace colorimétrique et d'unité de lumière (seconde passe, DEC-181) | `t3dd_base` | §3.3, §3.13 ; les conversions de couleur, plus tard, à `t3dd_math` (P3c) |
| Fil « périphérique » : un thread dédié qui attend un appareil (carte de capture, paquet du réseau, horloge extérieure) sans occuper de worker (seconde passe, DEC-181) | `t3dd_tasks` | `ordonnanceur.md` §3.23 ; la règle : §3.13 |
| Dessin de débogage : formes et textes écrits comme des données dans des tampons par pas, compilés à vide quand le module `debug` est absent (seconde passe, DEC-144) | `t3dd_debug_draw` (couche 1, nom réservé) | §3.15 ; la crate naît avec son premier dessin (P3b), pas en P1 |
| Fournisseur de versions : git appelé par son programme, derrière une interface qui admettra d'autres outils (seconde passe, DEC-145) | `t3dd_project` (outil) | §3.15 |

Un besoin commun qui apparaît plus tard s'ajoute à cette table par un amendement de ce
design ; il ne naît pas dans une crate de rendu ou de jeu.

### 3.9 Ce que ce design fournit aux six autres designs de P1, et ce qu'il leur laisse

| Design | Reçoit d'ici | Lui reste |
|--------|--------------|-----------|
| `ordonnanceur.md` | `CacheAligned<T>` ; le **contrat des arènes de tâche** (§6.1 : niveau (a) honoré, niveau (b) non offert) ; la page et la ligne de cache lues une fois (`read_machine_memory_facts`) ; `BoundedQueue<T>`, `SpscRing<T>` ; l'inscription de chaque worker et thread dédié au journal (§3.5) ; le contrat des **tâches de service** hors du graphe de frame (vidage du journal, lecture de la pression, relecture de la topologie ; le vidage des caches, lui, est le nœud S5 du lot de service, §3.7) et le signal de vidage des arènes (§6.4) ; les étapes `prepare` en parallèle et le lot de service où passent `install`, `trim`, `settings_changed`, `stop` (§3.7) ; la sonde d'allocation par tâche du mode diagnostic de C-2 (§12) | workers, vol de travail, classes de qualité de service, cœurs efficacité, crate-frontière éventuelle des appels au système |
| `ecs.md` | `RawHandle`, `define_handle!`, `Pool<T>` par blocs et sa règle de génération ; l'arène de tâche pour les données de travail d'un système ; `FastMap` ; `WorldPosition` (f64) et les maths ; l'étiquette mémoire par module | disposition des entités, format de l'identifiant d'entité pour la réplication (D12), détection de changement ; un module éteint n'a aucun système (DEC-101) ; `World::trim`, nœud de S5, pour ses magasins ; son journal de structure, borné par une règle qui lit `memory.allowed_bytes` (§6.3) |
| `frame.md` | `Nanos`, `NanoDuration`, `FrameIndex`, `TickIndex`, `MonotonicClock`, `UtcTime` ; `FrameBuffer<T>` pour ce qui traverse les étages ou attend la frontière ; le **point de service** à la frontière de frame, où le lot de service passe l'allumage d'un module (nœud S3) et le vidage des caches (nœud S5), et où le vidage du journal est posté à part, en tâche de service à charge fixe hors du lot (§3.7) | anneau des frames en vol (profondeur réglable), pas fixe, interpolation, pause |
| `commandes.md` | `ErrorCode` et `EngineError` à son enveloppe ; `RawHandle` et sa forme textuelle ; `IdSource` ; `UtcTime` ; le journal du moteur et ses commandes `journal.*` (§3.5, §9) ; `SequencedRing` pour ses anneaux d'événements et son journal de session ; `BoundedQueue` pour ses files ; l'annuaire, l'état et l'historique des modules (§3.6) ; l'étape `declare` ; `ContentHash` pour l'empreinte du catalogue | forme de la déclaration, transports, schémas, codes généraux ; « module absent » et « module éteint » comme réponses (DEC-101) ; le module `link` |
| `reglages.md` | la table des réglages de ce design (§9) ; l'étape `declare` qui inscrit les réglages d'un module ; les faits du socle, dont les quatre dossiers de l'utilisateur (`os.user_*_dir`, §3.7) | registre, portées, profils ; un réglage d'un module absent n'existe pas, celui d'un module éteint se lit et dit qu'il est éteint |
| `scene.md` | `StableId` et `IdSource` (la source des objets d'un document vit chez lui) ; `ContentHash`, `NameId` ; l'**annuaire des modules** (§3.6) pour nommer un module manquant | format, versions, migration ; état restaurable de la source d'identifiants ; ce qui est gardé tel quel d'un composant dont le module est absent (rien n'est perdu en silence) |

**Depuis la seconde passe** (DEC-181), tous reçoivent aussi d'ici `Rate`, `RationalTime`,
`Timecode`, `WallTime`, `ColorSpace` et `PhotometricUnit` (§3.3, §3.13) : `frame.md` pour la
cadence des pistes et des sorties, l'horloge image par image et les horloges extérieures ;
`reglages.md` pour ses types de réglage rationnel et d'espace colorimétrique ; `ecs.md` pour la
réflexion (unités de lumière, espace d'une couleur) ; `scene.md` pour le temps des courbes et
des pistes ; `commandes.md` pour les commandes datées sur le temps d'une séquence ;
`ordonnanceur.md` porte le fil « périphérique » (§3.8). Aucun ne redéfinit ces types.

Conventions communes que ces designs suivent sans les redéfinir : temps en entiers de
nanosecondes ; alignement des données partagées par `CacheAligned` ; aucune donnée de
frame hors d'une arène de tâche ou d'un `FrameBuffer` ; aucune `HashMap` de la bibliothèque standard
dans le moteur (`FastMap`) ; une étiquette mémoire par module au moins.

### 3.10 Un moteur qui aide l'auteur (décidé : DEC-108)

Lecture de « on doit être intelligent » (DEC-101) par l'agent qui conduit le chantier,
**confirmée par le mainteneur** (DEC-108, question 2 du §13) : le moteur conseille dans les
deux sens, retirer un module qui ne sert pas et ajouter celui qui manque. Les conseils se
lisent par `project.module.suggest` et dans la fenêtre des modules de l'éditeur (DEC-110) :

- **Un module pris qui ne sert à rien.** `project.module.suggest` croise ce que chaque
  module déclare fournir (`provides` : types de composants, sortes d'assets, familles de
  réglages) avec le contenu du projet : `t3dd_project` lit chaque fichier de scène et en passe
  les **octets** à `t3dd_scene::scan_types(file: &[u8]) -> Result<TypesUsed, SceneError>`
  (`scene.md` `35b7bf8` : une entrée-sortie reste chez celui qui l'ordonne), qui ne lit que
  les en-têtes de blocs, sans décoder les valeurs ; l'outil `t3dd` lie cette fonction par `t3dd_project` et, si une
  session tourne, avec ses compteurs (systèmes qui n'ont jamais travaillé). Il répond par
  une liste : module, raison, gain attendu (taille mesurée en P7). Il signale aussi une
  dépendance de module ajoutée à la main sans liste régénérée (§3.6).
- **Un module qui manque.** L'**annuaire des modules** (§3.6) est dans tout exécutable et
  dans les outils. Quand une scène nomme un type qu'aucun module présent ne fournit, le
  chargement le garde tel quel (`scene.md`), émet `scene.module_missing` avec le nom du
  module qui le fournit, et `project.module.suggest` le liste.
- **Un module pris par défaut qui manque au projet** (§3.2) : par exemple un module arrivé
  après la création du projet, comme la lumière indirecte en P10. `project.module.suggest`
  le liste à part, à titre d'information, sans le compter comme un manque.

### 3.11 `t3dd_math` : ce dont le moteur a besoin, l'interface commune, ce qu'il y a dessous

Le choix se fait sur les trois critères de DEC-102, dans cet ordre : **capable** (ce dont le
moteur aura besoin, chantiers à venir compris), **rapide** (la mesure), **réversible** (ce
que changer de bibliothèque toucherait). Cette lecture de DEC-102 est confirmée par le
mainteneur (DEC-108, question 7 du §13).

**La bibliothèque de maths de Trillion3D n'est ni une dépendance ni une source de code**
(DEC-122, qui remplace DEC-109). Le cœur prend, **calcul par calcul, la forme la plus rapide
mesurée** : glam en général, `wide` pour toute série où il est plus rapide que glam hors du
bruit (DEC-123). Là où la bibliothèque
de Trillion3D est plus rapide **hors du bruit** (règle de DEC-103), sa **méthode** est
réécrite dans `t3dd_math`, sous nos noms et sur nos types : c'est une réécriture, pas une
copie de son code, et rien de ce qu'elle tient d'Unreal n'entre (DEC-071). Dans les tables
qui suivent, « Trillion3D » désigne donc une **méthode mesurée**, comparée aux
bibliothèques ; jamais une crate dont le moteur dépendrait, ni du code qu'il reprendrait.
**L'égalité au bit près avec le moteur web n'est plus un critère du cœur** (DEC-122) : elle se
traite à l'export (`export-web.md`, P8b ; exigence au §13).

**Après la mesure** (`bench/resultats/P1/prep-maths.json`, §3.11.3) : la méthode de Trillion3D
gagne hors du bruit pour quatre calculs — la rotation d'un vecteur par un quaternion (`f32` et
`f64`), le test rayon contre boîte, le test sphère contre frustum et la normalisation, ces trois
en `f32` — et ces méthodes sont réécrites chez nous (§3.11.4, « Les méthodes réécrites »). glam
est le dessous de tout le reste, slerp compris ; `wide` porte les séries de M1 (`f32`, `f64`),
M5 `f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`) et M9, plus rapide que glam hors du bruit à toutes
les tailles mesurées (Q-M3, DEC-123) ; `ultraviolet` est écarté (Q-M4). La série de rotations
prend elle aussi `wide` (`f32x4`, `f64x2`), mesurée plus rapide hors du bruit que la méthode
réécrite et que glam (`bench/resultats/P1/prep-maths-rotation.json`, §3.11.3).

#### 3.11.1 Capable : les besoins, et ce que chaque candidate offre

Lu dans les sources le 2026-11-17 : glam 0.34.3 (dont `src/f32/neon/`, `src/camera/`),
`wide` 1.7.1, `ultraviolet` 0.10.0, la bibliothèque de Trillion3D (`packages/math/rust`,
commit `4daee7ff4c`). « Offert » veut dire : la candidate le fait telle quelle.

| Besoin du moteur (et le chantier où il arrive) | glam | Trillion3D | `wide` | `ultraviolet` | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|------|------------|--------|---------------|-----------------------------------------------|
| vecteurs, matrices 3×3 et 4×4, transformations affines, quaternions en `f32` (P1, partout) | offert ; NEON, SSE2, `simd128` pour les types alignés | partiel : tableaux `[f64; N]`, quelques fonctions génériques en `f32` | primitives seulement | offert | — |
| les mêmes en `f64` ; positions du monde et rendu relatif à la caméra (D12 ; P1, P6) | offert, scalaire | offert, scalaire | lots `f64x2`, `f64x4` | offert (option `f64`) | `WorldPosition` et `relative_to` : quelques dizaines de lignes chez nous, quel que soit le dessous |
| lots vectorisés sur des tranches, disposition SoA (T-CPU-2 ; P1, P3, P6b) | absent | absent | offert (primitives : `f32x4`, `f32x8`, `f64x4`, masques, `mul_add`) | offert (types SoA bâtis sur `wide` 0.7, une version en retard) | la couche de lots (`lanes`) s'écrit chez nous sur `wide`, ou sur `ultraviolet` si Q-M4 le donne |
| volumes englobants, rayons, frustum, tests d'intersection : culling (P3), picking (P3b), requêtes (P5, la physique a les siennes dans Jolt) | absent (seulement les matrices de frustum) | partiel : boîte alignée, rayon contre boîte, rayon contre triangle, point le plus proche, fusion de sphères ; pas de frustum | primitives | absent | `Aabb`, `Sphere`, `Ray`, `Plane`, `Frustum` et leurs tests, chez nous : quelques centaines de lignes et leurs tests |
| interpolation pour l'animation : slerp, nlerp ; quaternions doubles pour le skinning (P6b) | slerp, lerp ; pas de quaternion double | slerp de l'animation du web | — | rotors, slerp ; pas de quaternion double | le quaternion double, chez nous |
| matrices de projection : profondeur inversée, infinie, orthographique, regard (P2, P3) | **offert** (`perspective_infinite_reverse`, `orthographic`, `frustum`, `look_at`, droitier et gaucher) | absent (une pente de champ de vision) | — | offert (plusieurs conventions) | — |
| couleurs, espaces et courbes de transfert : sRGB, PQ et HLG pour la sortie à grande plage dynamique (T-RND-16, P3c) | absent | sRGB seulement | — | absent | les calculs des courbes (`color::TransferMath`) et les matrices d'espaces, chez nous ; le **nom** des courbes, `TransferCurve`, est à `t3dd_base` (amendement 2, §3.13) |
| bruit et suites à graine : générateurs, hachages, Sobol brouillé, bruit procédural (P6, P10) | absent (une option `rand`) | générateurs à graine, hachages Murmur, Sobol brouillé d'Owen ; pas de bruit | — | absent | le bruit procédural et les suites, chez nous |
| entiers et vecteurs entiers : grilles, cellules, voxels, coordonnées de texels (P3, P6) | **offert** (vecteurs entiers de 8 à 64 bits, signés et non signés) | une distance entière | `i32x4`, `i32x8`, `u32x8` | offert (option `int`) | — |
| demi-flottants et formats compressés pour le GPU : `f16`, `snorm`/`unorm`, normales octaédriques, formats partagés (P3, P4) | absent | normales octaédriques sur deux octets, octet unitaire | — | absent | les conversions, chez nous ; `f16` par la crate `half` (MIT OR Apache-2.0) si la bibliothèque standard ne l'offre pas encore en stable |
| géométrie des triangles : normales, aires, barycentriques, normale de Newell (P3, P4) | absent | **offert** | — | absent | chez nous |
| décomposition d'une matrice, Euler, inverse (P1, P3b) | offert | offert (décomposition, ordres d'Euler) | — | partiel | — |
| résultats identiques au bit près à ceux du moteur web (P4 cook, P8b export) | **non garanti** : ordre des opérations à lui ; l'option `libm` rend les fonctions transcendantes déterministes, pas l'ordre | **offert, par construction** | les opérations de base sont IEEE, pas les fonctions transcendantes | non garanti | **plus un besoin du cœur** (DEC-122) : l'égalité avec le web se traite à l'export (`export-web.md`, P8b ; exigence au §13) ; ligne gardée pour information |
| mêmes résultats d'une machine à l'autre (rejeu, réseau en P9) | avec l'option `libm` | offert | opérations de base | non établi | choisir la voie déterministe dans `t3dd_math` (réglage de build) : l'option `deterministic` prend la crate `libm` (amendement 2, §3.12, §10), pour glam par son option `libm` et pour nos propres fonctions en direct |
| cibles : x86-64 (SSE2, AVX2), aarch64 (NEON), WebAssembly (`simd128`) | SSE2, NEON, `simd128` ; pas d'AVX | scalaire ; `simd128` pour le produit de matrices | **SSE2, AVX, AVX2, NEON, `simd128`** | par `wide` 0.7 | les lots AVX2 passent par `wide` |
| sérialisation par notre réflexion (P1 `scene.md`, P4) | options `serde`, `rkyv` | — | — | options | nos types portent notre dérivation de réflexion ; rien à demander à la bibliothèque |

**Lecture.** Aucune candidate ne couvre tout. glam couvre le plus large (types, projections,
entiers, cibles) mais rien des volumes, des couleurs, du bruit, des formats GPU, ni de
l'identité avec le web ; Trillion3D couvre l'identité avec le web et la géométrie des
triangles, pas les lots ni les projections ; `wide` est la seule à couvrir les lots et AVX2.
L'identité avec le web n'est plus un besoin du cœur (DEC-122) : Trillion3D n'y est comparé
que par la vitesse de ses méthodes.

#### 3.11.2 La règle : pas de compromis

**Quand aucune candidate ne gagne partout, chacune sert là où elle est la meilleure,
derrière la même interface, et ce qui manque s'écrit chez nous** (DEC-102). Pour chaque
famille de besoins, la candidate retenue est, **parmi celles qui couvrent le besoin**, la
plus rapide à la mesure ; une candidate qui ne couvre pas un besoin ne gagne pas sur sa
seule vitesse. Concrètement, avant la mesure :

| Famille | Dessous proposé | Pourquoi |
|---------|-----------------|----------|
| types de base, projections, entiers, décompositions | glam (`f32` et `f64`) | le seul qui couvre tout cela sur toutes les cibles ; vitesse confirmée par Q-M1 |
| lots vectorisés | `wide` (ou `ultraviolet` selon Q-M4) | les seuls qui couvrent les lots, et `wide` seul couvre AVX2 ; Q-M3 dit pour quelles boucles un lot gagne |
| voie exacte (cook, export) | le code de Trillion3D, pour les boucles où Q-M2 l'exige ; sinon chez nous | le seul qui couvre l'identité avec le web — **abandonnée par DEC-122** : l'identité se traite à l'export |
| volumes et intersections, couleurs, bruit, formats GPU, quaternion double | chez nous, sur les types ci-dessus | aucune candidate ne les offre |

**Après la mesure, et après DEC-122** (chiffres et règles appliquées : §3.11.3) — calcul par
calcul, la forme la plus rapide mesurée :

| Famille | Dessous retenu | Par quelle règle |
|---------|----------------|------------------|
| types de base, projections, entiers, décompositions ; transformer des points (M1), produit de matrices (M2), composer une matrice (M3), slerp (M4-slerp), boîte transformée (M5), interpolation de transformations (M10), inverse (M11), en `f32` et en `f64` ; rayon contre boîte (M6) et normalisation (M8) en `f64` ; position relative à la caméra (M9) — en opération isolée, et en série là où aucune forme `wide` ne gagne (ligne des séries, plus bas) | glam, derrière nos enveloppes (§3.11.4, R2) | Q-M1 : glam plus rapide hors du bruit (et d'au moins 10 %, l'ancien seuil que DEC-130 retire) ; dans le bruit (M1 `f64`, M9), glam par repli ; seule candidate qui couvre M4-slerp `f32`, M10 `f32` et M11 |
| rotation d'un vecteur par un quaternion (M4-rotate, `f32` et `f64`) ; rayon contre boîte (M6), sphère contre frustum (M7) et normalisation (M8) en `f32`, opération isolée | la **méthode** de Trillion3D, **réécrite** dans `t3dd_math` sous nos noms (DEC-122 ; pas une copie de son code), sur nos types stockés (`Vec3`, `Quat`, `Ray`, `Aabb`, `Sphere`, `Frustum`, et `WorldPosition::offset_rotated` pour la rotation en `f64`) | Q-M1 et DEC-122 : Trillion3D plus rapide **hors du bruit** aux deux tailles pour chacun, et d'au moins 10 % (l'ancien seuil, que DEC-130 retire sans changer la liste) (§3.11.3) |
| séries (`lanes`) de M1 (`f32`, `f64`), M5 `f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`) et M9 | `wide` 1.7, disposition SoA, cachée par nos types | Q-M3 et DEC-123 : plus rapide que glam en AoS **hors du bruit**, aux quatre tailles mesurées pour chacune (§3.11.3) |
| série de rotations (M4-rotate, `f32` et `f64`) | `wide`, disposition SoA : `f32x4` en `f32`, `f64x2` en `f64` | DEC-123 : la plus rapide hors du bruit, face à la méthode réécrite (1,82 à 2,03 fois en `f32`, 1,32 à 1,36 fois en `f64`) et face à glam (3,73 à 4,11 ; 1,78 à 1,87), aux quatre tailles (§3.11.3) |
| autres séries (M2, M3, M4-slerp, M10, M11 ; M5 et M6 en `f64`) | glam en AoS **d'ici leur mesure** | aucune forme `wide` mesurée ; DEC-123 veut `wide` partout où il gagne : chacune se mesure en `wide` à `bench/maths-enveloppe` (L9), même règle (plus rapide que glam hors du bruit, DEC-103) |
| égalité au bit près avec le web | **aucune voie dans le cœur** ; traitée à l'export (`export-web.md`, P8b) | DEC-122 ; Q-M2 gardée comme information (§3.11.3) |
| volumes et intersections hors M6 et M7, couleurs, bruit, formats GPU, quaternion double | chez nous, sur les types ci-dessus | aucune candidate ne les offre (inchangé) |

`ultraviolet` n'entre pas (Q-M4). Les fonctions transcendantes de la bibliothèque de
Trillion3D (`scalar::acos`, `scalar::trig`, tirées de fdlibm) n'entrent pas (DEC-122) : le
slerp (M4-slerp) et l'interpolation de transformations (M10) prennent ceux de glam, la forme
la plus rapide mesurée (§3.11.3). **Sous l'option `deterministic`** (amendement 2), les
fonctions transcendantes viennent de la crate **`libm`** (§3.12, §10) : une dépendance tenue par
l'équipe de Rust (dépôt `rust-lang/compiler-builtins`), la même source que les replis de la
bibliothèque `core` (README de `libm` 0.2.16 : « fallback implementations for Rust's float math
functions in `core` »), sous licence MIT ; rien n'est repris de la bibliothèque de Trillion3D.
Sans l'option, elles restent celles de la bibliothèque standard, les plus rapides de chaque cible.

**Le repère et la projection, fixés ici** (amendement 2 ; `core-L2` les avait pris sans que le
design les dise). Le repère du monde et de la vue est **droitier**, **y vers le haut** ; la
caméra **regarde vers −z**. `perspective_infinite_reverse` rend une projection sans plan
lointain et à **profondeur inversée** : le plan proche va à la profondeur 1, l'infini à 0, sur
un intervalle de profondeur **[0, 1]**, celui de Metal, de Direct3D 12 et de Vulkan ; la
profondeur inversée garde la précision des réels au loin, là où elle manque. Ce que l'API
graphique attend de plus (le sens de l'axe vertical de l'écran, propre à chacune) est réglé par
P2 au moment de présenter, jamais dans `t3dd_math` : une seule convention dans tout le moteur,
les documents et les commandes. `orthographic` et `look_at` suivent le même repère. Test
`projection_convention_holds` (L2) : le point `(0, 0, -near)` va à la profondeur 1, un point
très lointain sur l'axe tend vers 0, `+y` reste en haut, `+x` à droite.

#### 3.11.3 Rapide : ce que tranche la mesure

Les questions du banc préparatoire `prep-maths` (demande versée à
`docs/plan/P1-bancs-preparatoires/core.md`, §12), avec leurs règles réécrites pour DEC-102 :

| Question | Règle de décision | Réponse de la mesure (`bench/resultats/P1/prep-maths.json`) |
|----------|-------------------|------|
| sous chaque famille de boucles chaudes (M1 à M11), quelle candidate ? | **parmi les candidates qui couvrent la famille** (§3.11.1) : la plus rapide au-delà du bruit, quelle que soit la taille du gain (DEC-130 ; le seuil de 10 % de la première règle tombe, sans changer aucun verdict : aucun écart hors du bruit n'y était sous 10 %) ; dans le bruit, celle qui couvre le plus de besoins (glam). Si c'est Trillion3D, hors du bruit, sa **méthode** est **réécrite** dans `t3dd_math`, sous nos noms et sur nos types (DEC-122) ; son code n'entre pas | **Q-M1, tranchée** (table « Q-M1 » ci-dessous) : **glam** pour M1 `f32`, M2, M3, M4-slerp, M5, M6 `f64`, M8 `f64`, M10, M11 ; **dans le bruit, donc glam** par repli, pour M1 `f64` et M9 ; **méthode de Trillion3D réécrite** (DEC-122), hors du bruit, pour M4-rotate (`f32` et `f64`), M6 `f32`, M7 `f32` et M8 `f32` |
| Trillion3D est-il indispensable là où l'identité avec le web compte ? | **n'est plus un critère du cœur** (DEC-122) ; l'identité avec le web se traite à l'export (`export-web.md`, P8b) | **information seulement** (table « Q-M2 ») : glam `f64` identique au bit près à la bibliothèque du moteur web compilée en natif sur la machine de mesure pour M1, M2, M3, M6 et M9 (la cible WebAssembly reste à vérifier à l'export) ; pas pour M4-rotate, M4-slerp, M5, M8 et M10 ; sans objet pour M7 et M11. Rien n'en découle dans le cœur |
| une voie SoA par `wide` dans les lots (T-CPU-2) ? | pour une boucle, dès que `wide` est plus rapide que glam AoS **hors du bruit** (DEC-123, qui remplace le seuil de 1,5 fois de la demande) ; les lots existent de toute façon (seule candidate qui couvre AVX2 et les tranches) | **Q-M3, tranchée** (table « Q-M3 ») : **lots SoA `wide`** pour M1 `f32` et `f64`, M5 `f32`, M6 `f32`, M7 `f32`, M8 `f32` et `f64`, M9 — hors du bruit aux quatre tailles mesurées pour chacune ; et, mesurée à part (DEC-123), la rotation en série M4-rotate (`f32x4`, `f64x2`) |
| `ultraviolet` plutôt que `wide` direct ? | seulement s'il est plus rapide au-delà du bruit (DEC-130 ; était : 10 %) **et** qu'il couvre ce que les lots demandent ; il tire `wide` 0.7 : deux versions de `wide` dans l'arbre, à peser | **Q-M4, tranchée** : `ultraviolet` **n'entre pas** ; il n'est jamais plus rapide que `wide` direct (table « Q-M4 ») |

##### Résultats de `prep-maths`

**Source.** `bench/resultats/P1/prep-maths.json`, mesuré le 2026-11-17 (départ
`2026-11-17T12:50:03Z`) sur la machine de mesure (MacBook Pro `Mac14,6`, Apple M2 Max,
8 cœurs performance et 4 efficacité, 96 Gio, macOS 27.0 `26A428`), au commit
`0d8b7af29aa4f04c5390644bf8db20b8942b2d0d` (relu identique à la fin, arbre propre au départ et
à la fin), toolchain `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1`. Commande, depuis la
racine, avec les deux variables que le résultat relève (`environment`) :

```
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
  cargo run --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths --
```

Versions résolues : glam 0.34.3, `wide` 1.7.1, `ultraviolet` 0.10.0 (qui tire `wide` 0.7.33),
`trillion3d-math` 0.1.0 au commit `4daee7ff4c15542f9ca551e409a1e1b7b178f0f3` du dépôt
`Trillion3D-Motor` (celui que demandait la demande), arbre du paquet
`dc437a0c6cd3e1fb9e5f5e9f527d5f0bb2202083`, sans changement local ; `libm` 0.2.16. Trois
variantes construites à part : `apple-m2` (Q-M1 à Q-M4), `apple-m2-glam-scalar` (Q-M5),
`apple-m1` (Q-M6). Par cas et par taille : 21 échantillons (7 dans chacun de 3 lancements
alternés), chacun d'au moins 20 ms, après 300 ms d'échauffement ; graine `20261117`.
Métrique : nanosecondes par élément ; médiane et écart interquartile (IQR) de tous les
échantillons. Durée : 802,8 s de mesure, 93,8 s de builds et de pause.

**Conditions de la machine.** Le résultat se dit **au repos** (`machine_at_rest: true`,
`not_at_rest_because` vide) au sens des critères du banc : aucun compilateur vu avant ni
après, charge au départ (182 %) sous la limite du banc (400 %), pression thermique 0 avant et
après, secteur, mode d'énergie `powermode 2`. Mais il a été lancé dans le mode de DEC-103
(refus des compilateurs levé, aucune attente), et la machine n'était pas vide : charge relevée
par `ps` de 179 % avant et de 91 % après (somme sur les cœurs), entre 36 % et 173 % après
chacun des neuf lancements ; moyennes de charge (1, 5, 15 min) 2,57 / 4,69 / 6,19 avant et
2,21 / 3,21 / 4,41 après ; programmes les plus actifs : une machine virtuelle (service
`Virtualization`, de 12 % à 69 %), le serveur de fenêtres, Docker, un terminal, une session
d'agent. Le fil de mesure n'avait pas de classe de qualité de service imposée (fiche du
banc) : la dispersion publiée est celle de ces conditions.

**Règle du bruit appliquée** (DEC-103, `result.noise_rule`) : un écart entre deux médianes ne
se lit que s'il dépasse deux fois le plus grand des deux IQR ; ce seuil est calculé par le
banc pour chaque comparaison (`noise_threshold`), et son verdict (`a faster`, `b faster`,
`in the noise`) est repris tel quel. Le seuil de décision de Q-M1 (10 %) était lu ici sur le
rapport des médianes (`ratio_b_over_a`, calculé par le banc) ; DEC-130 le retire : seul le
verdict du bruit décide. Une famille, ci-dessous, est
une boucle dans une précision : le banc ne compare jamais deux précisions entre elles.

**Q-M1** — N = 1 024 ; N = 65 536 (les deux tailles de la demande). Médiane (IQR) en ns par
élément. Rapport = Trillion3D ÷ glam, calculé : au-dessus de 1, glam est plus rapide.

| Famille | glam | Trillion3D | Seuil du bruit | Rapport | Décision |
|---------|------|------------|----------------|---------|----------|
| M1 `f32` | `Affine3A::transform_point3a` 0,458 (0,009) ; 0,456 (0,021) — `Mat4::transform_point3` 0,536 (0,010) ; 0,543 (0,009) | `transform_point_f32` 1,032 (0,028) ; 1,028 (0,024) | 0,057 ; 0,049 | 2,253 ; 2,256 (face à `Mat4` : 1,925 ; 1,894) | glam |
| M1 `f64` | 0,911 (0,020) ; 0,917 (0,022) | `transform_point` 0,917 (0,023) ; 0,911 (0,026) | 0,046 ; 0,052 | 1,007 ; 0,993 | **dans le bruit** : glam par repli |
| M2 `f32` | `Mat4 * Mat4` 2,133 (0,068) ; 2,136 (0,075) — `Affine3A * Affine3A` 1,600 (0,045) ; 1,912 (0,045) | `multiply_matrix4::<f32>` 15,758 (0,330) ; 15,720 (0,215) | 0,659 ; 0,430 | 7,388 ; 7,360 (`Affine3A` : 9,849 ; 8,220) | glam |
| M2 `f64` | 4,788 (0,126) ; 5,103 (0,126) | `multiply_matrix4::<f64>` 16,640 (0,326) ; 16,899 (0,349) — par lot 16,277 (0,521) ; 16,512 (0,303) | 0,651 ; 0,698 (par lot : 1,041 ; 0,606) | 3,476 ; 3,312 (par lot : 3,400 ; 3,236) | glam |
| M3 `f32` | 3,122 (0,060) ; 3,098 (0,035) | écrite, 8 l. : 3,606 (0,074) ; 3,605 (0,053) | 0,148 ; 0,105 | 1,155 ; 1,163 | glam |
| M3 `f64` | 2,893 (0,068) ; 2,963 (0,041) | `compose_trs` 3,581 (0,131) ; 3,682 (0,047) | 0,262 ; 0,094 | 1,238 ; 1,243 | glam |
| M4-rotate `f32` | `Quat * Vec3A` 2,339 (0,046) ; 2,324 (0,045) | écrite, 3 l. (formule de `quaternion::rotate`) : 1,139 (0,039) ; 1,140 (0,022) | 0,092 ; 0,090 | 0,487 ; 0,490 | **méthode de Trillion3D réécrite** : écart 1,199 ; 1,185, hors du bruit |
| M4-rotate `f64` | `DQuat * DVec3` 2,102 (0,066) ; 2,112 (0,041) | `quaternion::rotate` 1,533 (0,032) ; 1,528 (0,038) | 0,133 ; 0,081 | 0,729 ; 0,724 | **méthode de Trillion3D réécrite** : écart 0,569 ; 0,583, hors du bruit |
| M4-slerp `f32` | `Quat::slerp` 6,710 ; 6,726 | absente (son slerp est en `f64` seulement) | — | — | glam, seule candidate qui couvre |
| M4-slerp `f64` | 21,175 (1,015) ; 37,072 (0,381) | `slerp_arc` + `slerp_weights` 27,108 (1,264) ; 42,157 (0,440) | 2,527 ; 0,880 | 1,280 ; 1,137 | glam |
| M5 `f32` | écrite, 5 l. : 1,519 (0,034) ; 1,541 (0,044) | écrite, 5 l. : 3,695 (0,076) ; 3,675 (0,046) | 0,152 ; 0,092 | 2,432 ; 2,384 | glam |
| M5 `f64` | écrite, 5 l. : 3,433 (0,056) ; 3,408 (0,090) | `box_transform_batch` 24,986 (1,288) ; 38,090 (0,562) | 2,576 ; 1,124 | 7,279 ; 11,177 | glam |
| M6 `f32` | écrite, 5 l. : 1,749 (0,047) ; 1,763 (0,018) | écrite, 8 l. (ordre de `ray_span`) : 1,098 (0,028) ; 1,111 (0,024) | 0,094 ; 0,048 | 0,628 ; 0,630 | **méthode de Trillion3D réécrite** (opération isolée) : écart 0,651 ; 0,652, hors du bruit |
| M6 `f64` | écrite, 5 l. : 1,965 (0,061) ; 1,993 (0,037) | `ray_box::ray_aabb` 4,765 (0,164) ; 4,830 (0,103) | 0,327 ; 0,207 | 2,426 ; 2,423 | glam |
| M7 `f32` | écrite, 3 l. (`Vec4::dot`) : 2,273 (0,056) ; 2,251 (0,025) | écrite, 3 l. (`vecn::dot`) : 1,327 (0,027) ; 1,333 (0,021) | 0,111 ; 0,049 | 0,584 ; 0,592 | **méthode de Trillion3D réécrite** (opération isolée) : écart 0,946 ; 0,918, hors du bruit |
| M8 `f32` | `Vec3A::normalize` 0,918 (0,022) ; 0,917 (0,016) | écrite, 1 l. (`vec3::divide` par `vecn::length`) : 0,723 (0,021) ; 0,715 (0,018) | 0,044 ; 0,037 | 0,788 ; 0,780 | **méthode de Trillion3D réécrite** (opération isolée) : écart 0,195 ; 0,202, hors du bruit |
| M8 `f64` | 0,840 (0,016) ; 0,842 (0,018) | `vec3::normalize` 1,044 (0,023) ; 1,040 (0,017) | 0,045 ; 0,036 | 1,243 ; 1,235 | glam |
| M9 `f64` → `f32` | 0,457 (0,011) ; 0,451 (0,007) | écrite, 1 l. : 0,458 (0,012) ; 0,451 (0,008) | 0,024 ; 0,016 | 1,002 ; 1,000 | **dans le bruit** : glam par repli |
| M10 `f32` | 16,748 ; 16,721 | absente (slerp en `f64` seulement) | — | — | glam, seule candidate qui couvre |
| M10 `f64` | 34,255 (1,332) ; 44,737 (0,910) | écrite, 5 l. : 41,857 (1,885) ; 51,857 (1,270) | 3,771 ; 2,540 | 1,222 ; 1,159 | glam |
| M11 `f32`, `f64` | 3,216 ; 3,241 (`f32`) — 5,180 ; 5,318 (`f64`) | absente : pas d'inverse | — | — | glam, seule candidate qui couvre |

Aucun écart hors du bruit n'y tombe sous 10 % : le cas que la première règle ne disait pas
(hors du bruit mais à moins de 10 %) ne se présente pas, et DEC-130, qui prend tout gain
au-delà du bruit, ne change donc aucune décision de cette table. Les verdicts sont les mêmes à N = 16 et à
N = 1 048 576 (information). « Écrite, n l. » : la boucle la plus courte écrite par le banc
avec les opérations de la candidate dans cette précision (fiche du banc) ; par la règle de
couverture du banc, la candidate couvre alors la famille. L'exactitude des formes `f32` de
Trillion3D qui gagnent ne coûte rien face à glam : part identique au résultat `f64` arrondi
de 4,92 % contre 5,55 % (M4-rotate) et de 42,2 % contre 33,9 % (M8), erreur relative maximale
4,7·10⁻⁷ contre 5,1·10⁻⁷ et 1,9·10⁻⁷ contre 2,0·10⁻⁷ ; 100 % des décisions identiques en M6
et M7 pour les deux.

**Vérification de DEC-122, point 2** (« seulement si son avantage est hors du bruit »). Pour
les cinq familles où Trillion3D est devant — quatre méthodes, la rotation comptant pour deux
familles (`f32` et `f64`) — l'écart des médianes (calculé ici) dépasse le seuil
du bruit du banc aux deux tailles, et le banc donne le verdict `b faster` à chacune :
M4-rotate `f32` 1,199 ; 1,185 contre 0,092 ; 0,090 — M4-rotate `f64` 0,569 ; 0,583 contre
0,133 ; 0,081 — M6 `f32` 0,651 ; 0,652 contre 0,094 ; 0,048 — M7 `f32` 0,946 ; 0,918 contre
0,111 ; 0,049 — M8 `f32` 0,195 ; 0,202 contre 0,044 ; 0,037. Le verdict est le même à N = 16 et
à N = 1 048 576. Aucun de ces cinq avantages n'est dans le bruit : les quatre méthodes sont
réécrites (cinq familles). Pour M6, M7 et M8 en `f32`, cela vaut pour l'opération **isolée** ; **en série**, la
forme la plus rapide mesurée est le lot `wide` (Q-M3), plus rapide aussi que la méthode de
Trillion3D (médianes à N = 1 024 : 0,614 contre 1,098 ; 0,970 contre 1,327 ; 0,283 contre
0,723 ; comparaison lue ici, que le banc ne fait pas).

**Q-M2 (information seulement, DEC-122)** — exactitude de glam `f64` face à Trillion3D `f64`,
sur les 1 048 576 éléments de la plus grande taille (variante `apple-m2` ; les mêmes chiffres
dans les trois variantes). L'égalité au bit près avec le web n'est plus un critère du cœur :
ces chiffres ne décident rien ici ; ils servent à l'export (`export-web.md`, P8b), qui saura
d'avance quels calculs du cœur diffèrent. « Identique » veut dire ici : identique à la bibliothèque du moteur web compilée en natif sur la machine de mesure ; l'identité avec la cible WebAssembly reste à vérifier à l'export.

| Boucle | Part identique au bit près | ULP max | Erreur relative max | glam `f64` identique à la bibliothèque du moteur web (natif, machine de mesure) ? |
|--------|---------------------------|---------|---------------------|-------------------------------|
| M1 | 100 % | 0 | 0 | oui, sur cette machine |
| M2 | 100 % | 0 | 0 | oui, sur cette machine |
| M3 | 100 % | 0 | 0 | oui, sur cette machine |
| M4-rotate | 3,889 % | 1 146 880 | 1,3·10⁻¹⁵ | non (et la méthode réécrite n'est pas tenue de l'être) |
| M4-slerp | 4,455 % | 1 482 077 | 7,1·10⁻¹⁶ | non |
| M5 | 76,610 % | 393 216 | 1,5·10⁻¹⁵ | non |
| M6 | 100 % des décisions (la sortie de la boucle est la décision) | — | — | oui, sur cette machine |
| M7 | pas de forme glam `f64` (la demande n'en a pas) | — | — | sans objet ; les formes `f32` de glam et de Trillion3D rendent 100 % des décisions de la forme `f64` de Trillion3D |
| M8 | 44,551 % | 1 | 1,9·10⁻¹⁶ | non |
| M9 (`f64` → `f32`) | 100 % (au bit près, en `f32`) | 0 | 0 | oui, sur cette machine |
| M10 | 5,585 % | 62 065 846 | 1,0·10⁻¹⁵ | non |
| M11 | Trillion3D n'a pas d'inverse | — | — | sans objet |

Ces parts sont celles de la machine de mesure (aarch64), de cette toolchain et de cette
charge ; l'identité de glam avec le web n'est garantie par rien.

**Q-M3** — `wide` face à glam en AoS ; règle de DEC-123 : `wide` entre dès que son avantage
est hors du bruit. Rapport glam ÷ `wide` (calculé par le banc) : au-dessus de 1, `wide` est plus
rapide. N = 16 ; 1 024 ; 65 536 ; 1 048 576. Médianes de `wide` en ns par élément ; glam dans la
forme que le moteur emploie (`Affine3A` en M1 `f32`, la plus rapide de glam).

| Boucle | `wide` (largeur la plus rapide) | Rapport face à glam | Seuil du bruit | Verdict du banc | Décision |
|--------|--------------------------------|---------------------|----------------|-----------------|----------|
| M1 `f32` | `f32x4` 0,349 ; 0,340 ; 0,343 ; 0,345 | 1,316 ; 1,347 ; 1,330 ; 1,383 (face à `Mat4` : 1,642 ; 1,576 ; 1,585 ; 1,619) | 0,028 ; 0,019 ; 0,042 ; 0,077 | `wide` plus rapide aux quatre | **`wide`** |
| M1 `f64` | `f64x2` 0,687 ; 0,681 ; 0,682 ; 0,771 | 1,396 ; 1,337 ; 1,343 ; 1,219 | 0,051 ; 0,040 ; 0,044 ; 0,132 | `wide` plus rapide aux quatre | **`wide`** |
| M5 `f32` | `f32x4` 1,177 ; 1,149 ; 1,157 ; 1,327 | 1,292 ; 1,323 ; 1,332 ; 1,369 | 0,043 ; 0,074 ; 0,089 ; 0,296 | `wide` plus rapide aux quatre | **`wide`** |
| M6 `f32` | `f32x4`, quatre boîtes par rayon : 0,645 ; 0,614 ; 0,624 ; 0,628 | 2,739 ; 2,850 ; 2,826 ; 2,796 | 0,040 ; 0,094 ; 0,037 ; 0,106 | `wide` plus rapide aux quatre | **`wide`** |
| M7 `f32` | `f32x4` 0,999 ; 0,970 ; 0,972 ; 0,985 — `f32x8` 0,992 ; 0,965 ; 0,964 ; 0,999 | 2,271 ; 2,344 ; 2,316 ; 2,348 — 2,287 ; 2,355 ; 2,335 ; 2,316 | 0,075 ; 0,111 ; 0,049 ; 0,169 | `wide` plus rapide aux quatre | **`wide`** |
| M8 `f32` | `f32x4` 0,337 ; 0,283 ; 0,282 ; 0,286 (`f32x8` 0,324 à N = 16) | 2,744 ; 3,244 ; 3,256 ; 3,226 (`f32x8` : 2,848 ; 3,240 ; 3,265 ; 3,240) | 0,036 ; 0,044 ; 0,031 ; 0,047 | `wide` plus rapide aux quatre | **`wide`** |
| M8 `f64` | `f64x4` 0,638 ; 0,593 ; 0,591 ; 0,755 | 1,376 ; 1,416 ; 1,423 ; 1,128 (`f64x2` : 1,381 ; 1,406 ; 1,395 ; 1,134) | 0,061 ; 0,031 ; 0,036 ; 0,048 | `wide` plus rapide aux quatre | **`wide`** |
| M9 | `f64x4` puis `f32` : 0,289 ; 0,239 ; 0,279 ; 0,402 | 1,754 ; 1,915 ; 1,616 ; 1,355 | 0,025 ; 0,021 ; 0,160 ; 0,028 | `wide` plus rapide aux quatre | **`wide`**, aux quatre tailles |

Pour M9, l'avantage est hors du bruit aux quatre tailles, mais de peu à N = 65 536 : écart des
médianes 0,172 (calculé ici) pour un seuil de 0,160. Les seules comparaisons dans le bruit sont
celles des largeurs moins rapides (`f32x8` face à `Affine3A` en M1 à N = 16 et 1 048 576,
`f64x4` face à `DAffine3` en M1 à N = 1 048 576) : sans effet, la largeur la plus rapide est
hors du bruit. M8 n'est pas dans la liste des boucles de Q-M3 de la demande ; le banc l'a
mesurée parce que la table des boucles nomme `wide` pour elle, et la règle vaut « pour une
boucle » : elle s'y applique. La largeur d'un lot est un choix de L2, par cible (huit voies
servent AVX2) ; sur la machine de mesure, `f32x4` est nettement devant `f32x8` en M1
(0,340 contre 0,414 à N = 1 024). Ces séries ne valent que **en série** : une opération isolée
reste sur glam, ou sur la méthode réécrite (Q-M1). Nos types cachent la forme par paquets au
reste du moteur (DEC-123, §3.11.4).

**Rotation d'une série de vecteurs (DEC-123), mesurée.** Source :
`bench/resultats/P1/prep-maths-rotation.json`, mesuré le 2026-11-17 (départ
`2026-11-17T16:33:09Z`), commit `7cc865a5885ddb73d46d7d968e6f786667fb4229`, `rustc 1.100.0
(0ef1bc386 2026-11-09)`, variante `apple-m2` seule, boucle M4-rotate seule ; même commande que
le banc des maths, avec `T3DD_PREP_MATHS_LOOPS=M4-rotate` et `T3DD_PREP_MATHS_VARIANTS=apple-m2`
(et, comme la première mesure, `T3DD_BENCH_ALLOW_COMPILERS=1`, `T3DD_BENCH_WAIT_LIMIT_SECONDS=0`).
Le résultat se dit au repos (`machine_at_rest: true`) : charge par `ps` 80 % avant, 111 % après,
moyennes de charge 3,41 / 8,00 / 7,18 avant et 3,87 / 7,35 / 6,99 après, pression thermique 0 ;
machine virtuelle et serveur de fenêtres actifs (environ 21 % chacun au départ). 54,1 s de
mesure. **Règle : la plus rapide hors du bruit gagne** (DEC-103). Médianes en ns par élément,
N = 16 ; 1 024 ; 65 536 ; 1 048 576 ; rapports calculés par le banc.

| Précision | `wide` retenu | Face à la méthode réécrite (comparaison « DEC-123 ») | Face à glam (« Q-M3 ») | Verdict |
|-----------|---------------|------------------------------------------------------|------------------------|---------|
| `f32` | `f32x4` : 0,602 ; 0,581 ; 0,577 ; 0,638 | méthode 1,199 ; 1,167 ; 1,172 ; 1,160 — rapport 1,991 ; 2,010 ; 2,029 ; 1,818 — seuil 0,048 ; 0,035 ; 0,048 ; 0,065 | glam `Quat * Vec3A` 2,374 ; 2,385 ; 2,369 ; 2,377 — rapport 3,941 ; 4,108 ; 4,102 ; 3,727 — seuil 0,090 ; 0,038 ; 0,069 ; 0,148 | `wide` plus rapide hors du bruit aux quatre tailles, face aux deux |
| `f64` | `f64x2` : 1,167 ; 1,164 ; 1,181 ; 1,204 | méthode 1,584 ; 1,564 ; 1,562 ; 1,584 — rapport 1,357 ; 1,344 ; 1,323 ; 1,316 — seuil 0,034 ; 0,052 ; 0,074 ; 0,070 | glam `DQuat * DVec3` 2,178 ; 2,159 ; 2,146 ; 2,144 — rapport 1,866 ; 1,855 ; 1,817 ; 1,780 — seuil 0,076 ; 0,080 ; 0,061 ; 0,148 | `wide` plus rapide hors du bruit aux quatre tailles, face aux deux |

**Largeur.** Le banc ne compare pas les largeurs entre elles ; lues ici avec la même règle sur
les médianes et IQR du résultat (calcul de l'architecte) : `f32x4` est devant `f32x8` hors du
bruit à N = 16 et 65 536 (écarts 0,052 et 0,026 pour des seuils de 0,025 et 0,022), dans le
bruit à 1 024 et 1 048 576 ; `f64x2` est devant `f64x4` hors du bruit à N = 16 et 1 024 (0,086 et
0,034 pour 0,028 et 0,031), dans le bruit à 65 536 et 1 048 576. La plus large n'est jamais
devant : `f32x4` et `f64x2` sont retenues sur la machine de mesure ; la largeur reste un
choix de L2 par cible (AVX2). `f32x8` et `f64x4` battent aussi la méthode réécrite et glam hors
du bruit aux quatre tailles. **Exactitude** : les formes `wide` `f64` rendent 100 % des
résultats de la méthode réécrite au bit près (même formule) ; en `f32`, la part identique au
résultat `f64` arrondi est la même que celle de la méthode (4,92 %), erreur relative maximale
4,7·10⁻⁷. **Rappel, information** : `ultraviolet` (`Rotor3x8`), écarté, est plus lent que
`wide` `f32x4` hors du bruit aux quatre tailles (0,839 ; 0,804 ; 0,799 ; 0,798). Les
comparaisons Q-M1 de cette mesure redisent celles de la première (méthode devant glam hors du
bruit, rapports 0,488 à 0,505 en `f32`, 0,725 à 0,739 en `f64`).

**Décision** : la rotation **en série** prend `wide` (`f32x4`, `f64x2`) ; la rotation
**isolée** reste la méthode réécrite (Q-M1). Le cas « dans le bruit » ne se présente pas : la
lecture provisoire qui le couvrait tombe.

**Q-M4** — `ultraviolet` face à `wide` direct, N = 1 024 ; 65 536 ; 1 048 576. M1 `f32` :
`Mat3x8 * Vec3x8 + Vec3x8` 0,421 ; 0,419 ; 0,422 contre `wide` `f32x4` 0,340 ; 0,343 ; 0,345
(`wide` plus rapide hors du bruit) et contre `f32x8` 0,414 ; 0,408 ; 0,416 (dans le bruit). M7
`f32` : `Vec3x8::dot` 0,974 ; 0,965 ; 0,991, dans le bruit face aux deux largeurs de `wide`.
`ultraviolet` n'est jamais plus rapide au-delà du bruit (lu avec DEC-130 ; il ne l'était pas
non plus de 10 %) : **il n'entre pas**, et l'arbre garde une seule
version de `wide`.

**Q-M5 (information)** — glam avec et sans sa voie NEON, N = 1 024 ; 65 536 : l'écart **n'est
pas dans le bruit** partout. La voie NEON gagne sur M1 `Affine3A` (sans elle : 1,48 et 1,46 fois
plus lent), M2 `f32` (`Mat4` 1,11 et 1,12 ; `Affine3A` 3,41 et 2,85), M4-slerp `f32` (1,79 et
2,96), M5 `f32` (3,01 et 3,01) et M10 `f32` (1,49 et 2,30). Elle **perd** sur M1 `Mat4` (sans
elle : 0,88 et 0,84), M4-rotate `f32` (0,66 et 0,67), M6 `f32` (0,76 et 0,75), M7 `f32` (0,58 et
0,59) et M8 `f32` (0,83 et 0,83). M3 `f32` et M11 `f32` : sans NEON plus rapide à N = 1 024
(0,96 et 0,92), dans le bruit à 65 536. Toutes les formes `f64`, scalaires dans les deux
builds, sont dans le bruit. Ce que cela dit des familles où
Trillion3D gagne : en M7, glam sans NEON (1,326 ; 1,327) égale la forme de Trillion3D
(1,327 ; 1,333) — c'est la forme scalaire qui gagne, plus que le code de Trillion3D ; en
M4-rotate, M6 et M8 `f32`, Trillion3D reste devant glam sans NEON (1,139 contre 1,550 ;
1,098 contre 1,330 ; 0,723 contre 0,764 à N = 1 024). La règle de Q-M1 ne compare pas glam
scalaire : la décision reste celle de Q-M1.

**Q-M6 (information)** — les 128 comparaisons `apple-m2` face à `apple-m1` (toutes les formes
`f32`, quatre tailles) sont **dans le bruit** : le niveau `apple-m2` n'apporte rien de
mesurable aux maths. Information pour T-BUILD-2 et P7 (DEC-096).

**Information hors des règles.** En M4-rotate `f32`, la forme SoA d'`ultraviolet`
(`Rotor3x8 * Vec3x8`, mesurée pour information) fait 0,774 ; 0,782 ns par élément, contre
1,139 ; 1,140 pour la méthode de Trillion3D et 2,339 ; 2,324 pour glam ; aucune question ne porte sur un
lot de rotation, et aucune forme `wide` n'en a été mesurée. `ultraviolet` étant écarté (Q-M4,
DEC-122), la forme SoA de la rotation se mesure avec `wide` (DEC-123, plus haut).

##### Ce que la mesure ne tranche pas proprement

1. **La méthode réécrite n'est pas la forme mesurée.** En M4-rotate `f32`, M6 `f32`, M7 `f32`
   et M8 `f32`, la forme de Trillion3D qui gagne est une boucle de 1 à 8 lignes écrite par le
   banc avec les fonctions génériques de la bibliothèque, pas une fonction qu'elle offre en
   `f32`. Ce qui est réécrit chez nous est la méthode (§3.11.4, « Les méthodes réécrites »),
   pas ce code. En M6, la forme mesurée omet la branche d'un inverse infini, que le protocole
   n'atteint jamais : notre fonction doit la garder, et sa vitesse avec la branche n'est pas
   mesurée. `bench/maths-enveloppe` (§12) mesure chaque méthode réécrite face à glam ; le
   design n'en tire pas de règle nouvelle, le mainteneur dira s'il en veut une.
2. **Le repos de la machine.** Le résultat se dit au repos au sens du banc ; il a pourtant été
   lancé sans attente, refus des compilateurs levé, avec une machine virtuelle et Docker
   actifs. Les écarts qui décident sont tous loin du seuil du bruit, sauf M9 à N = 65 536
   (Q-M3). Une mesure sur une machine vide reste possible au rapport de P1 (DEC-103).

#### 3.11.4 Réversible : nos types, la bibliothèque à l'intérieur

DEC-102 veut que changer de bibliothèque ne limite rien. Trois formes possibles :

| Forme | Ce qu'un changement de bibliothèque toucherait | Temps de build | Vitesse | Ce qui empêche une autre crate de dépendre de la bibliothèque |
|-------|-----------------------------------------------|----------------|---------|----------------------------------------------------------------|
| **R1** types de la bibliothèque réexportés | **tout appel d'une méthode** de ces types dans tout le moteur, et tout format qui écrirait leur disposition | le plus court | aucun coût | rien : leurs méthodes sont celles de la bibliothèque |
| **R2** types à nous qui enveloppent, partout (`#[repr(transparent)]`, champ privé, méthodes `#[inline]` qui délèguent) | **l'intérieur de `t3dd_math` seulement** | plus long : `t3dd_math` compile les méthodes qui délèguent ; ne touche que `t3dd_math`, et seulement ce qui est employé est générique | nul si chaque méthode est mise en ligne : **à vérifier** (ci-dessous) | le champ privé : aucune crate ne peut atteindre le type de la bibliothèque |
| **R3** types à nous, simples (`#[repr(C)]`, `x, y, z`), pour les données stockées et les lots ; opérations par des fonctions de `t3dd_math` ; types de la bibliothèque seulement à l'intérieur | l'intérieur de `t3dd_math` seulement | le plus long côté API (chaque opération écrite) | une conversion à chaque opération isolée (chargement dans un registre SIMD) ; nulle dans un lot | aucun type de la bibliothèque n'est visible |

**Retenue : R2**, avec la disposition mémoire de R3 pour ce qui est **stocké** : les
composants et les documents stockent nos types simples (`Vec3`, `Quat`, `Mat4` à nous, champs
publics, sans alignement SIMD imposé), et les opérations isolées passent par les types
enveloppes (`Vec3A`, `Affine`…) dont la conversion depuis un type stocké est une méthode
`#[inline]`. C'est la forme qui laisse le choix ouvert au moindre coût : un changement de
bibliothèque ne touche que `t3dd_math`, la vitesse est celle de la bibliothèque si la mise en
ligne tient, et nos formats ne dépendent pas d'une disposition étrangère. L'API grandit à la
demande : une méthode n'existe chez nous que quand une crate en a besoin (pas de recopie
des centaines de méthodes de glam). `dev.math_usage.measure` le suit : par crate du moteur,
les éléments publics de `t3dd_math` (types, fonctions, méthodes, constantes) qu'elle nomme,
et les éléments publics que personne ne nomme — candidats au retrait. C'est une lecture du
texte, comme `dev.math_api.check` ; un relevé pour le rapport, sans seuil ni étape.

**Comment se vérifie le « sans coût ».** Banc annoncé `bench/maths-enveloppe` (code du
moteur, mesuré après l'implémentation) : les boucles M1 à M11 écrites avec nos types et
avec glam directement, sur la machine de mesure ; **seuil : dans le bruit** (écart sous
deux fois le plus grand écart interquartile). Plus un test de la crate qui compare, pour
quelques fonctions témoins, le code machine produit en `release` avec et sans
l'enveloppe (même nombre d'instructions).

**Comment le contrôle empêche une autre crate de dépendre de la bibliothèque.**

1. `crate-graph` refuse toute crate autre que `t3dd_math` qui dépend de `glam`, `wide` ou
   `ultraviolet` (DEC-072, déjà la règle ; le contrôle s'ajoute au lot d'outillage) ;
2. ces dépendances sont **privées** dans les métadonnées de `t3dd_math` (`public-deps` ne
   les nomme pas) ;
3. dans `t3dd_math`, un test refuse toute signature publique qui nomme `glam::`, `wide::`
   ou `ultraviolet::` (lecture du source par l'outillage, `dev.math_api.check`), et le
   champ des enveloppes est privé : une autre crate ne peut ni nommer ni atteindre un type
   de la bibliothèque. Limite : c'est une lecture du texte ; Cargo ne vérifie pas encore les
   dépendances privées (§2, EX-2), il le fera quand l'option sera stable.

**Aucune voie exacte dans le cœur** (DEC-122). L'égalité au bit près avec le moteur web
n'est plus un critère du cœur : aucun module `exact`, aucun code de Trillion3D dans le dépôt,
aucun test de valeurs de référence du web dans `t3dd_math`. Elle se traite à l'export
(`export-web.md`, P8b ; exigence au §13), qui reçoit les chiffres de Q-M2 (§3.11.3) comme
information. **Garde-fou** : `crate-graph` refuse toute dépendance vers la crate
`trillion3d-math`, partout dans le workspace (et `cargo-deny` refuse sa licence) ; seuls les
projets de banc hors du workspace la lient.

**Les méthodes réécrites (DEC-122).** Pour les seuls calculs où la méthode de Trillion3D est
plus rapide que glam **hors du bruit** (§3.11.3, vérification de DEC-122 ; le seuil de 10 % tombe par DEC-130, sans changer la liste), la
méthode est **réécrite** dans `t3dd_math` :

- **une réécriture, pas une copie** : notre code, écrit sous nos noms, sur nos types stockés
  (`Vec3`, `Quat`, `Ray`, `Aabb`, `Sphere`, `Frustum`, `WorldPosition` : R2), selon
  `07-conventions-rust.md` (Rust sûr, aucune valeur en dur, commentaires en anglais) ; aucun
  fichier, aucun identifiant ni commentaire de Trillion3D n'entre ;
- **rien de ce qu'elle tient d'Unreal** (DEC-071) : les méthodes ci-dessous sont des
  procédés publics du métier, et la lecture du §8 n'a rien trouvé d'Unreal dans cette
  bibliothèque ; la relecture de conformité du lot L2 le vérifie méthode par méthode ;
- **rien d'autre** : ni ses fonctions transcendantes (`scalar::acos`, `scalar::trig`, tirées
  de fdlibm, origine Sun : elles n'entrent pas, et la question de leur licence tombe), ni son
  slerp, ni ses boîtes, ni sa décomposition, ses suites, ses couleurs ou sa géométrie des
  triangles ; slerp (M4-slerp) et interpolation de transformations (M10) prennent glam ;
- **mesurée après coup** : `bench/maths-enveloppe` (§12) compare chaque méthode réécrite à
  glam ; l'identité avec le web n'est pas demandée.

| Calcul | Méthode mesurée (forme de Trillion3D, pour mémoire) | Ce que nous écrivons | Où elle sert |
|--------|------------------------------------------------------|----------------------|--------------|
| M4-rotate `f64` | rotation d'un vecteur par un quaternion par deux produits vectoriels, en scalaire sur trois composantes | la même méthode, chez nous, en `f64` | `WorldPosition::offset_rotated` (§4) et toute rotation `f64` isolée ; en série : le lot `wide` (`f64x2`), DEC-123, §3.11.3 |
| M4-rotate `f32` | la même méthode, en `f32` scalaire (non par les types SIMD de glam) | la même, en `f32` | la rotation d'un `Vec3` par un `Quat` (types stockés), isolée ; en série : le lot `wide` (`f32x4`), DEC-123, §3.11.3 |
| M6 `f32` | test rayon contre boîte par dalles, en scalaire, axes l'un après l'autre | la même, **branche de l'inverse infini comprise** (§3.11.3, « Ce que la mesure ne tranche pas proprement », point 1) | `Ray` contre `Aabb`, isolé ; en série : le lot `wide` |
| M7 `f32` | marge d'une sphère contre six plans par produits scalaires sommés dans l'ordre, en scalaire | la même | `Sphere` contre `Frustum`, isolé ; en série : le lot `wide` |
| M8 `f32` | normalisation par division de chaque composante par la longueur, en scalaire | la même | normalisation d'un `Vec3` isolé ; en série : le lot `wide` |

Partout ailleurs, nos enveloppes (`Vec3A`, `Affine`, et celles qui naîtront à la demande, en
`f32` comme en `f64`) délèguent à glam (R2) ; les séries (`lanes`) de M1 (`f32`, `f64`), M5
`f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`) et M9 sont écrites sur `wide` (DEC-123) ; leurs
signatures ne nomment que nos types (tranches de `Vec3`, `WorldPosition`, `Aabb`…), la
disposition par paquets reste à l'intérieur de `t3dd_math`.

`std::simd` n'est toujours pas stable en 2026 (suivi https://github.com/rust-lang/rust/issues/86656,
lu le 2026-11-17) : la voie SIMD portable reste `wide` sur le canal stable (DEC-097).

### 3.12 Le multijoueur par défaut : compositions, rôles d'un même programme, calcul identique (DEC-136)

**La règle.** Tout est pensé pour le multijoueur dès P1 ; un jeu solo peut retirer les modules
du réseau et du serveur, et ne paie alors rien pour eux (DEC-136 et sa précision du
2026-11-18 : « qui peut le plus peut le moins »). Le socle porte trois choses pour cela : les
**compositions** de modules qu'un projet produit, les **rôles** qu'un même programme sait
prendre, et la place exacte de **`math.deterministic`**.

**Trois compositions, un seul code de jeu** (DEC-101 : un programme est un choix de modules, pas
une autre base de code).

| Composition | Hôte (`HostKind`) | Modules | Ce qui n'y est pas |
|-------------|-------------------|---------|--------------------|
| **jeu solo** | `Game` | les modules choisis par le projet, **sans** `net` (P9) ni `server` (P9b) | rien du multijoueur : ni les options `rollback`, `paired-tracks`, `replication` des crates du socle (`commandes.md` §3.16, `ecs.md` §3.17, `frame.md` §3.15), ni transport ; un seul monde, qui fait foi |
| **jeu en réseau** (rejoindre une partie, en héberger une) | `Game` | les mêmes, plus `net`, qui active ces trois options | — |
| **serveur dédié** (P9b) | `Server` | les seuls modules dont les métadonnées nomment l'hôte `server` (`hosts`, §3.6), plus `net` et `server` | fenêtre, entrées, carte graphique, rendu, son, interface du jeu : leurs modules ne nomment pas `server` |

Ce que P1 en pose : l'hôte `Server` existe déjà (§4) ; chaque design de module dit, dans ses
métadonnées, s'il vit sur un serveur (`hosts`), et l'annuaire porte ces hôtes
(`KnownModule::hosts`, §3.6) ; le contrôle `dev.crate_graph.check` refuse, dans le graphe d'un
programme construit pour l'hôte `server`, un module qui ne le nomme pas (§3.6, ligne ajoutée,
passe LT1, test `server_graph_refuses_client_module`) ; la **marque de construction** (§3.6) dit
en plus si les options `rollback`, `paired-tracks` et `replication` sont là, et
`project.module.check_presence` le rend : c'est la preuve, sur le binaire livré, qu'un jeu solo
n'embarque rien du multijoueur. La commande qui produit le programme serveur d'un projet est à
P9b.

**Le réseau, pris par défaut** (DEC-147, qui ferme la question 13 du §13). Un nouveau projet
prend `net` (P9), pas `server` (P9b), qui ne sert qu'aux projets qui livrent un serveur dédié ;
`project.module.suggest` dit à l'auteur d'un jeu qui n'emploie aucune commande ni aucun type du
réseau qu'il peut retirer `net`. D'ici P9, le module n'existe pas ; la table du §3.2 le nomme,
comme la lumière indirecte d'ici P10.

**Les rôles d'un même programme** (`engine.role`, réglage de la façade, lu au démarrage, posé par
le projet ou par la ligne de commande `--role`). Le rôle décide des pistes que la façade crée ;
il ne change pas le code du jeu. Les noms disent ce que fait la machine du joueur ; ils
remplacent ceux du métier (« listen », « dedicated », « bot »), moins clairs pour l'auteur, et ne
reprennent ni les rôles des pistes (`frame.md` §3.15) ni les origines d'une action
(`commandes.md` §3.16) :

| Rôle | Pistes au démarrage | Il faut | Sans ce qu'il faut |
|------|---------------------|---------|--------------------|
| `solo` (défaut) | une piste `authority` | rien | — |
| `local_pair` | une `authority` et un `mirror`, appariés (`frame.md` §3.15) : le test local à plusieurs, la preuve de l'accord | l'option `paired-tracks` | démarrage refusé : `engine.role_needs_option {option}` |
| `host` (le joueur héberge) | une paire, plus un transport ouvert aux autres joueurs ; DEC-168 : deux ordinateurs jouent ainsi ensemble sans serveur externe, en réseau local ou en connexion directe | le module `net` (P9), qui prend `paired-tracks` : l'option sert donc aussi un jeu livré qui héberge, pas seulement le test | `engine.role_needs_module {module: "net"}`, avec la commande qui l'ajoute |
| `join` (le joueur rejoint une partie distante) | une piste `predicting`, son autorité est distante | `net` (P9) | idem |
| `server` | une piste `authority` par canal, aucun étage de sortie | un programme construit pour l'hôte `Server`, avec `net` et `server` (P9b) | `engine.role_needs_host {host: "server"}` dans un autre programme |
| `scripted_player` | un joueur sans fenêtre qui joue par commandes (DEC-132), branché par `join` | `net` (P9) ; P9b pour en lancer beaucoup | idem |

**Hôte, profil de lancement, rôle.** `HostKind` dit **pour quoi le programme est construit**
(`Game`, `Editor`, `Tool`, `Server`) ; `HostProfile` dit **comment il est lancé** (`Development`,
`ShippedGame`, `Headless`) ; le rôle dit **ce qu'il joue**. Un programme `Server` se lance
toujours en `Headless` et n'admet que le rôle `server` ; un programme `Game` lancé en `Headless`
(la CI, un banc) admet `solo`, `local_pair` et `scripted_player`.

**Comment la façade crée les pistes d'un rôle, sans dépendre des options.** Pour tout rôle qui
joue sur la machine (`solo`, `local_pair`, `host`), la façade crée d'abord la piste principale
**comme en solo** : la première piste créée, donc la même `WorldSeed` (tirée de la graine de
session et du rang de création, `ecs.md` §3.17) qu'un monde solo de la même session — l'égalité de
`solo_matches_paired` (`frame.md` §12) en dépend. Pour `local_pair`, la piste est créée en pause ;
la façade envoie alors, avant de lancer le conducteur, la commande `frame.pairing.create` (par son
nom, au registre), qui s'exécute au nœud S2 de la première frontière de cette piste : elle lui
adjoint un miroir neuf (rang 1, qui reçoit la graine de l'autorité) et fait du miroir la piste
principale ; aucune piste n'est créée puis retirée. Puis la façade reprend la paire. Si l'option
manque, la commande n'existe pas, et le démarrage est refusé avec `engine.role_needs_option`. La
façade ne nomme ainsi aucun type de l'option, et aucun lot n'attend un lot qui naît après lui (le
test du rôle `local_pair` avec l'option est à `frame-L9`, dans un fichier de test de l'exemple ;
celui des refus à `core-L7`). Les autres rôles passent de même par les commandes de leurs modules
(P9, P9b).

**`math.deterministic` : où il est exigé, ce qu'il garantit, ce qu'il ne garantit pas.** DEC-136
garde le calcul identique d'une machine à l'autre comme **option du projet**, pas comme défaut :
le monde qui fait foi corrige les clients, qui n'ont donc pas à calculer au bit près comme lui.

| Usage | `math.deterministic` exigé ? | Pourquoi |
|-------|:---:|----------|
| jeu solo, serveur qui fait foi et ses clients (le défaut) | non | la correction rattrape les écarts (`frame.md` §3.15) |
| rejeu, tests, accord solo contre pistes appariées, sur **le même binaire et la même plateforme** | non | la même suite d'opérations donne le même résultat sur la même cible (`frame.md` §3.11) |
| rejouer sur une autre architecture une partie enregistrée ailleurs (un rapport de bug d'un joueur, x86-64, rejoué sur un Mac) | **oui** | sinon les fonctions transcendantes et la fusion multiplication-addition diffèrent au dernier bit |
| jeu entre pairs sans serveur qui fait foi (marche liée ou retour en arrière entre pairs : combat, stratégie), si un projet le choisit (P9) | **oui** | chacun calcule la vérité ; un bit d'écart est une partie différente |
| comparer au bit près, entre deux architectures, les empreintes d'un client et du serveur (`ecs.md` §3.17) | **oui** | sans l'option, P9 compare avec une tolérance, ou seulement sur la même famille de machines |

Ce que l'option **garantit**, pour tout ce qui passe par `t3dd_math` : les fonctions
transcendantes (sinus, cosinus, tangente, arc sinus, arc cosinus, arc tangente et `atan2`,
exponentielle, logarithme, puissance…) par une implémentation portable, **la crate `libm`**
(amendement 2 ; la voie `libm` de §3.11.1, ligne « mêmes résultats d'une machine à l'autre »),
jamais celle du système : glam la prend par son option `libm` (qui tire `libm` sans ses options,
donc sans le chemin propre à une architecture), et `t3dd_math` l'appelle en direct pour ses
fonctions à lui. Ses seules routines propres à une architecture (`sqrt`, `fma`, `rint`) rendent
le résultat exact de la norme IEEE 754, le même que la voie logicielle ; la clé du workspace la
prend sans options de toute façon. **Précision publiée** : le test
`deterministic_transcendentals_error_published` mesure, fonction par fonction, l'écart le plus
grand en unités du dernier chiffre (ulp) contre une référence calculée en `f64` puis arrondie,
sur le jeu d'entrées de `deterministic_values_match_fixture` et un balayage régulier de chaque
domaine ; seuil : 1 ulp pour les fonctions `f32` ; une fonction au-delà est publiée et revient
par amendement. Les versions écrites par `core-L2` avant cet amendement (sin, cos, exp, ln,
atan, asin, acos, atan2, tan, pow, de 1 à 3 ulp) sont retirées : moins précises, et une surface
de calcul à prouver seuls (§11). Aucune fusion multiplication-addition implicite (une seule opération arrondie deux
fois, partout) ; un ordre fixe dans les réductions des séries (`lanes`), indépendant de la
largeur des registres. **Seconde passe (T-CPU-13, DEC-154)** : la largeur des lots est fixée à
la compilation, la même sur toutes les cibles (quatre `f32`, deux `f64`), jamais « la plus large
disponible » ; le `mul_add` de `wide`, qui arrondit une fois avec une instruction fusionnée et
deux fois sans (documentation de `wide`, `f32x8::mul_add`, citée par l'étude
`etude-p1-socle-memoire.md` §2.9), est interdit sous l'option et remplacé par une
multiplication puis une addition ; un choix du jeu d'instructions à l'exécution (si
`fearless_simd` est adopté, T-CPU-12) ne bascule jamais, sous l'option, entre un chemin avec et
un chemin sans fusion. Un test de la crate refuse, sous l'option, tout appel à `mul_add` des
séries (lecture du texte, comme `dev.math_api.check`). **Ce qui le prouve** : un test (`deterministic_values_match_fixture`) compare
à des valeurs figées dans le dépôt les résultats d'un jeu d'entrées choisies (bornes,
sous-normaux, grands arguments des fonctions trigonométriques), au bit près ; la CI le joue sur les
trois systèmes, donc en x86-64 et en aarch64. wasm32 est conçu sans être prouvé en P1 : le même
test entre dans la sortie web à P8b (`export-web.md`). Ce qu'elle **ne garantit pas** : l'ordre
d'une réduction écrite par le jeu (une somme sur des lignes passe par `ReduceInOrder` d'`ecs.md`
§3.8, qui la fixe) ; le parcours d'une table de hachage (aucune donnée du monde ne se calcule en
parcourant une `FastMap`, ce que la relecture vérifie) ; les bibliothèques tierces (la physique,
P5, dit ce que Jolt garantit) ; la carte graphique. Les empreintes ramènent toujours les NaN à un
seul motif (`ecs.md` §3.17), avec ou sans l'option. Son coût se mesure par `bench/maths-enveloppe`
avec l'option allumée `[à mesurer : bench/maths-enveloppe, option deterministic]`.

**Des joueurs, et plusieurs mondes, dès le socle.** `PlayerId` (32 bits) vit dans `t3dd_base`,
avec deux valeurs réservées, `PlayerId::WORLD` (une commande envoyée par un système) et
`PlayerId::FIRST_LOCAL` (0, le joueur d'un jeu solo) ; les commandes de jeu en portent un
(`commandes.md` §3.16). Rien dans le socle ne suppose un seul monde ni un seul joueur : les
compteurs du processus (`WorldId`, sources d'identifiants) sont des identifiants, jamais un état
de jeu ; la graine d'un monde se tire de la graine de session et de son rang de création
(`ecs.md` §3.17), donc la même au rejeu. La fonction à compteur que `Random` emploie (`ecs.md`
§3.17) est une des « suites à graine » de `t3dd_math` (§3.8).

**Le serveur sans fenêtre, dès P1.** Un hôte `Headless` tourne déjà sans fenêtre (`T-PIL-2`),
son journal se lit par commande (`journal.read`, §3.5) et il s'arrête dans l'ordre par
`engine.stop` (§9). Ce que P9b ajoute, et pourquoi pas ici : le programme serveur et sa
commande de construction, la sortie de son journal dans un format que lit un orchestrateur, et
l'arrêt avec délai sur un signal du système — ils n'ont de sens qu'avec un programme déployé.

### 3.13 Le temps du film et de la vidéo, la couleur et la lumière, les fils de périphérique (DEC-181)

Le moteur ne sert pas qu'au jeu (DEC-177) : le cinéma, la télévision, la production virtuelle et
la réalité virtuelle comptent le temps autrement. Une cadence entière ne sait pas dire 23,976
images par seconde ; une séquence à 30 images par seconde jouée contre une vidéo à 29,97 dérive
d'environ 108 images par heure (calcul de l'étude `etude-usages-hors-jeu.md` §9.3, un facteur
1001/1000 sur 108 000 images). Le mainteneur a décidé de poser ce temps dès P1 (DEC-181) : le
coût est petit maintenant, une migration plus tard serait lourde.

**`Rate`, la cadence rationnelle.** Deux entiers, `num` (32 bits, au moins 1) et `den` (32 bits,
non nul) : la cadence vaut `num / den` images ou pas par seconde. Elle est **toujours rangée
réduite** (48/2 devient 24/1 : une écriture canonique, pas une correction de sens), donc deux
cadences égales ont la même forme. Forme textuelle : `120` quand `den = 1`, sinon `24000/1001`.
Un nombre décimal (`29.97`) est **refusé** avec le code `base.rate_decimal` et la forme exacte à
écrire en indice (`30000/1001`) : deviner la fraction serait une correction silencieuse
(REG-14). L'instant de l'image ou du pas `k` vaut `⌊k × 10⁹ × den / num⌋` nanosecondes, calculé
en entiers de 128 bits : `k` sous 2⁶⁴, 10⁹ sous 2³⁰ et `den` sous 2³² laissent le produit sous
2¹²⁶, sans débordement possible. Chaque instant se calcule depuis `k`, jamais par une somme :
**aucune dérive**, même sur une journée. Une cadence dont la période tombe sous la nanoseconde
(`num > 10⁹ × den`) est **refusée** (`base.rate_period_under_ns`) : deux images y auraient le même
instant, et aucun inverse ne pourrait les séparer.

**L'inverse, `index_at`** (corrigé à la préparation de la validation, DEC-223) : l'image qui
contient un instant est **la dernière image dont l'instant est au plus `ns`**, et elle vaut
`⌊((ns + 1) × num − 1) / (10⁹ × den)⌋`, en entiers de 128 bits (`ns` est un `Nanos` de 64 bits,
donc `(ns + 1) × num` reste sous 2⁹⁶). La forme des passes précédentes, `⌊ns × num / (10⁹ × den)⌋`,
était **fausse** : l'instant d'une image est arrondi par défaut à la nanoseconde, si bien que,
quand la période n'est pas un nombre entier de nanosecondes, l'image commence un peu avant la
fraction exacte, et cette forme la rangeait dans l'image d'avant. À 120 images par seconde,
l'image 1 commence à 8 333 333 ns, et l'ancienne forme rendait 0 pour cet instant. Le banc
`prep-temps-rationnel` l'a compté par des calculs en entiers, les mêmes sur toute machine : de
1 381 020 à 6 912 000 images perdues ou doublées par jour, de 24000/1001 à 120 (fiche du banc,
règle 3 ; aucun chronométrage n'entre dans ce compte). **Preuve de la forme retenue**, avec
`D = 10⁹ × den` : `⌊k × D / num⌋ ≤ ns` ⟺ `k × D / num < ns + 1` ⟺ `k × D ≤ (ns + 1) × num − 1`
(des entiers) ⟺ `k ≤ ⌊((ns + 1) × num − 1) / D⌋`. La plus grande image qui commence au plus à
`ns` est donc exactement cette valeur. La période valant au moins une nanoseconde, les instants
croissent strictement, et pour tout `k` : `index_at(instant(k)) = k` et
`index_at(instant(k + 1) − 1) = k` — aucune image perdue ni doublée. Le résultat tient en 64
bits (il ne dépasse jamais `ns`). Test : `rate_instants_exact_over_a_day` (§12, lot L1), qui
vérifie les deux égalités sur chaque image d'une journée.

**Le coût, deux points à trancher par la mesure** (§13, « Préparation de la validation »,
points C-M1 et C-M2 ; aucun ne change une valeur rendue, seulement le chemin du calcul) :

- **À trancher par la mesure — la voie `den = 1`** (C-M1). Défaut : quand `den = 1` et que le
  produit tient en 64 bits, le calcul se fait en 64 bits, la formule d'une cadence entière ; un
  jeu à 120 pas par seconde ne paie donc rien de plus. C'est l'option la plus probable : sur les
  cibles 64 bits, une division de 128 bits passe par une fonction de la bibliothèque du
  compilateur, une division de 64 bits par une instruction (fiche de `prep-temps-rationnel`,
  « Les formes de T1 » et « Conçu, non mesurable ici »). Banc : `prep-temps-rationnel`, partie
  T1, règle 2. Règle (DEC-103, DEC-130) : la branche ne part que si la formule unique de 128
  bits est **plus rapide au-delà du bruit** que la formule entière à chaque cadence entière ;
  dans le bruit, la branche reste et se remesure (option retenue par la conformité ; la règle
  2 de la fiche, qui la retirait dans le bruit, est alignée).
- **À trancher par la mesure — au-delà de 64 bits** (C-M2). Quand `k × 10⁹ × den` (ou
  `(ns + 1) × num`) dépasse 2⁶⁴ — après environ 3,6 jours d'images à 60000/1001, 8,9 jours à
  24000/1001, 4,9 ans à 120 —, la division de 128 bits prend son chemin long. Défaut : la même
  formule de 128 bits, exacte partout. Candidate : la **forme décomposée**, `k = q × num + r`,
  instant = `q × 10⁹ × den + ⌊r × 10⁹ × den / num⌋` ; pour l'inverse, avec `D = 10⁹ × den`,
  `ns + 1 = q × D + r` (`0 ≤ r < D`) : si `r = 0`, l'image vaut `q × num − 1` (et `q ≥ 1`,
  puisque `ns + 1 ≥ 1` : aucun débordement par le bas), sinon `q × num + ⌊(r × num − 1) / D⌋`
  (de `⌊((q × D + r) × num − 1) / D⌋`, le terme `q × num` sortant entier). Les deux ne font que des divisions de 64 bits quand
  `num × 10⁹ × den` tient en 64 bits, ce qui est vrai des cadences du film et de la télévision.
  Banc : `prep-temps-rationnel`, famille `past_64_bits` (publiée aujourd'hui sans règle),
  complétée de cette forme. Règle (DEC-103, DEC-130) : la forme décomposée prend le chemin long,
  et seulement lui (la moitié haute du produit choisit la branche), si elle est plus rapide
  au-delà du bruit à chaque cadence où elle s'applique ; dans le bruit, la formule unique reste.

Ces deux choix ne sont **pas des réglages** : les formes rendent la même valeur au bit près, elles
ne changent aucun comportement (règle n°4 : un réglage porte une valeur de comportement) ; un
réglage ajouterait un test lu à chaque appel. Changer d'option, ce sont quelques lignes dans
`Rate::instant_ns` et `Rate::index_at_ns`, derrière une interface inchangée, tenues par le même
test.

**`RationalTime`, un instant ou une durée en images.** Un entier signé de 64 bits et sa `Rate`.
Deux valeurs de cadences différentes se comparent exactement, par produit croisé en entiers de
128 bits. Changer de cadence (`rescale`) dit toujours son arrondi (`floor`, `nearest`, `ceil`) :
aucun arrondi caché. Le temps des courbes et des pistes d'un document (`scene.md`) et les
commandes datées sur le temps d'une séquence (`commandes.md`) s'écrivent avec lui.

**`Timecode`, le code temporel.** Heures, minutes, secondes, images, et un format
(`TimecodeFormat { rate: Rate, drop_frame: bool }`). Les **images sautées** suivent la règle
publique du code temporel de la télévision : au début de chaque minute qui n'est pas un multiple
de dix, les numéros d'image 0 et 1 sont sautés à 30000/1001 (0 à 3 à 60000/1001) ; aucune image
n'est perdue, seuls des numéros le sont, si bien que l'heure du code suit l'heure réelle. Ce
format n'est admis qu'à ces deux cadences (`base.timecode_drop_frame_invalid` sinon). Les
conversions entre code et numéro d'image sont exactes dans les deux sens ; un code qui nomme un
numéro sauté est refusé (`base.timecode_skipped`) ; au-delà de 24 heures, la conversion rend à part
le nombre de jours écoulés, jamais un code qui reboucle en silence. Forme textuelle :
`01:00:00:00`, et `01:00:00;00` (point-virgule avant les images) quand les images sont sautées.
Aucune bibliothèque n'est prise : la règle est courte, et la seule bibliothèque libre relevée
pour le code temporel audio (`libltc`) est sous LGPL, refusée par DEC-061 (étude, §4.4).

**`WallTime`, l'horloge murale.** `Nanos` reste le temps du moteur : monotone, depuis le
démarrage, il ordonne et mesure. L'horloge murale dit **l'heure du monde**, pour se caler sur une
autre machine, un code temporel de diffusion ou une horloge de réseau de précision (P9c). Une
`WallTime` est une **lecture prise au même instant que l'horloge monotone** : les nanosecondes
depuis l'époque Unix, l'échelle (`utc` ou `tai`), la source (`system` en P1 ; `ptp`, `timecode`,
`given` quand une source extérieure la fournit, `frame.md` §3.16), une incertitude, et le
`Nanos` de la lecture. `WallClock::sample()` lit l'horloge du système entre deux lectures de
l'horloge monotone (`MonotonicClock`, donc `std::time::Instant` depuis l'amendement 3 : son `at`
se compare à tout `Nanos`, de n'importe quel fil) et donne l'écart des deux comme incertitude. Elle n'est **jamais lue dans
une frame** : par un service, par un fil de périphérique ou par une commande. `UtcTime` reste le
type de l'audit (`commandes.md` l'emploie) ; `WallTime::utc()` en rend un.

**`ColorSpace` et `PhotometricUnit`, des étiquettes.** Une couleur sans son espace est ambiguë,
une lumière sans son unité aussi. `ColorSpace` nomme l'espace : `srgb`, `linear_srgb`,
`display_p3`, `linear_display_p3`, `rec2020_linear`, `rec2100_pq`, `rec2100_hlg`, `acescg`,
`aces2065_1`, `cie_xyz_d65`, et `named` pour un espace qu'un projet déclare (une configuration de
gestion des couleurs, P3c) ; chaque valeur connue porte en données ses primaires, son blanc et sa
courbe de transfert, sans aucun calcul ici (les conversions vivront dans `t3dd_math`, P3c).
**Qui possède le nom des courbes** (amendement 2 : `core-L1` avait écrit `TransferCurve` ici et
`core-L2` `color::ColorCurve` dans les maths, deux énumérations aux mêmes valeurs, `Linear`,
`Srgb`, `Pq`, `Hlg`). Le nom est une **étiquette**, comme `ColorSpace` qui la porte : il vit ici,
**`TransferCurve`**, et seulement ici. `t3dd_math` n'a plus d'énumération à lui : `color` réexporte
`TransferCurve` et lui donne ses calculs par un trait, `TransferMath` (`encode`, `decode`), écrit
dans les maths. `t3dd_base` ne peut pas dépendre de `t3dd_math` (il n'a qu'une dépendance
tierce, `quanta`), alors que `t3dd_math` peut dépendre de `t3dd_base` sans boucle : c'est ce que
fait cet amendement, et c'est ce qu'il faudra de toute façon en P3c, quand les maths
convertiront d'un `ColorSpace` à l'autre. `PhotometricUnit` nomme l'unité d'une grandeur de lumière :
`lm` (flux), `cd` (intensité), `lx` (éclairement), `nit` (luminance, candela par mètre carré),
`ev100` (exposition). La réflexion de `ecs.md` les attache à un champ ; le document les écrit ;
l'éditeur les affiche. **`NameKey`**, le nom que porte `ColorSpace::Named` : `t3dd_base` n'a pas les
noms internés (`NameId` vit dans `t3dd_collections`, au-dessus), donc un nom court gardé en place,
**32 octets** (une longueur sur un octet et 31 octets de texte), copiable, sans allocation ; sa
grammaire est celle d'un segment de nom du moteur : `snake_case` en ASCII, `[a-z][a-z0-9_]*`, de 1 à
31 octets ; sa forme textuelle est le texte lui-même ; un nom plus long ou hors grammaire est refusé
(`base.name_key_invalid`), jamais tronqué. Test : `name_key_grammar_and_bounds` (L1). Rien n'est converti en silence : un champ d'unité `lm` reçu en `cd` est
refusé avec les deux unités.

**Le fil « périphérique ».** Une carte de capture, un paquet du réseau, une horloge extérieure ou
un casque font attendre un thread dans le système. Ce thread n'est jamais un worker : c'est un
**thread dédié de rôle `Peripheral`**, créé par l'ordonnanceur pour le module qui en a besoin
(`ordonnanceur.md` §3.23), déclaré `Sleeping` (il attend presque toujours), d'une classe réglable,
haute pour une horloge extérieure. Il ne touche aucun monde : ce qu'il lit part par un anneau à
un producteur (`SpscRing`) et un réveil (`WakeHandle` de `frame.md`). Rien ne se code en P1 au-delà
du rôle : les appareils arrivent en P2 et en P9c.

**Le son, à l'échantillon près** (seconde passe, étude `docs/references/etude-audio.md` §4 et
§7). Une commande ou un événement sonore se date à l'échantillon : c'est un `RationalTime` dont la
cadence est celle de l'appareil (`48000/1`) — **nom arrêté avec `commandes.md`** : `RationalTime` est
à la fois l'instant de séquence et l'instant en échantillons ; la forme « échantillon » de la cible
d'une commande porte un `RationalTime` à la cadence de l'appareil, jamais un `u64` nu, et la durée d'un bloc s'écrit de même (`128` à
`48000/1`, soit 2,67 ms) ; aucun type de plus. La comparaison exacte d'un instant en échantillons à
un pas de la simulation ou à une image d'une séquence vient du produit croisé (ci-dessus).
**La file sans attente d'un producteur à un consommateur** que demandent le son, le réseau et
l'entrée est déjà au socle : `SpscRing<T>` (§3.4), sur `rtrb` 0.4.1 (MIT OR Apache-2.0, retenu par
Q-G1) : sans attente des deux côtés, sans verrou, sans allocation après sa création, donc
utilisable par le fil temps réel du son. `triple_buffer`, que l'étude écarte, est sous MPL-2.0,
refusée (DEC-061) : il n'entre pas. Test : `spsc_ring_never_waits_nor_allocates` (L4).

**Sans fenêtre ne veut pas dire sans carte graphique.** `HostProfile::Headless` dit seulement
qu'il n'y a pas de fenêtre ; une machine de rendu d'une ferme de calcul (P9b) est sans fenêtre,
avec les modules de la carte graphique. Les modules présents le disent, pas le profil.

### 3.14 Toutes les plateformes, tous les matériels : les chemins du socle (DEC-142, DEC-148)

La machine du mainteneur n'est pas une référence (DEC-148) : elle sert à mesurer. Ce socle ne
suppose ni mémoire unifiée, ni taille de page, ni ligne de cache, ni nombre ou type de cœurs, ni
jeu d'instructions. Ce qu'il ne peut pas lire, il le dit (`memory.status`, `engine.info`). Chaque
chemin qui dépend du matériel ou du système est écrit ; celui qui ne tourne pas sur la machine de
mesure est compilé et testé par la CI des trois systèmes, et « conçu sans être mesuré ».

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS, iPadOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-------------|-------------|-----|-------|------|
| allocateur global (T-CPU-3, DEC-153) | mimalloc | mimalloc, non vérifié | mimalloc | **allocateur du système** | mimalloc | **allocateur du système** | celui du kit, par la même ligne | celui de la cible WebAssembly (P8b) | l'allocateur du système | mesuré sur macOS (`prep-memoire`) ; le reste conçu ; l'écart sur téléphone se publie quand un appareil existe, sans changer le défaut (DEC-153) |
| gros blocs rendus au système (T-CPU-9) | `memmap2`, mémoire anonyme | non vérifié | idem Windows | idem Windows | idem Windows | idem Windows | par l'interface du kit | aucun : la mémoire linéaire ne se rend pas (P8b) | mimalloc et les voies de la question 11 | à mesurer par B3 sur macOS ; conçu ailleurs (§6.7) |
| pré-chauffage des pages (T-CPU-10) | écrire les pages par le thread qui s'en sert | idem Windows | idem, et le conseil « remplir pour écrire » sur un bloc direct (noyau 5.14 et suivants) | idem Windows | idem Windows | idem Windows | idem Windows | sans objet | rien de plus | à mesurer par B2 sur macOS, plateforme par plateforme (§6.7, DEC-194) |
| grandes pages (T-CPU-7) | pages larges par mimalloc, avec le droit du système, demandées avant le lancement | non vérifié | conseil `HugePage` sur un bloc direct aligné sur 2 Mio | non | aucune pour un programme (§6.3) : refus dit | aucune : refus dit | non vérifié | sans objet | pages ordinaires | éteint par défaut (DEC-154) ; tests de CI |
| taille de page | lue | lue | lue (4, 16 ou 64 Kio sur ARM) | lue (4 ou 16 Kio) | lue (16 Kio) | lue (16 Kio) | lue | 64 Kio (la page de WebAssembly) | 4 Kio pour les arrondis, dit | tests de CI à 4, 16 et 64 Kio par faits fournis (T-CPU-16) |
| ligne de cache | lue (x86-64) ; constante sur ARM | constante | lue | lue | lue | lue | constante | constante | 128 octets | mesuré sur macOS |
| mémoire permise | physique en P1 (objet de tâche non lisible sans `unsafe`, §6.3) | non vérifié | groupe de contrôle | groupe de contrôle | physique | physique | non vérifié | la mémoire linéaire permise (P8b) | la physique, dit | conçu |
| plusieurs nœuds mémoire (NUMA) | l'arène d'un worker est créée **et touchée** par son thread ; le groupe de processeurs du worker suit son affinité souple (`ordonnanceur.md` §3.23) | non vérifié | idem : la page naît sur le nœud du thread qui la touche (politique par défaut du noyau) | un seul nœud | un seul nœud | un seul nœud | non vérifié | un seul nœud | un seul nœud | conçu, non mesuré : aucune machine à plusieurs nœuds |
| SIMD des séries (T-CPU-2, T-CPU-12) | niveau de base et niveau x86-64-v3 livrés côte à côte, choisis au lancement (T-BUILD-2, T-ECS-7) ; choix à l'exécution par `fearless_simd` s'il gagne au banc | non vérifié | idem Windows sur x86-64 ; NEON sur ARM | NEON | NEON | NEON | non vérifié | `simd128` (P8b) | scalaire | NEON mesuré (`prep-maths`) ; x86-64 conçu |
| calcul identique d'une architecture à l'autre (T-CPU-13) | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | — | test de CI sur aarch64, x86-64 et `wasm32-wasip1` (§12, étape `xarch-identity` de LT7) |
| horloge monotone, `MonotonicClock` (amendement 3) | `std::time::Instant` (`QueryPerformanceCounter`) | non vérifié | `std::time::Instant` (`CLOCK_MONOTONIC`) | idem Linux | `std::time::Instant` (`CLOCK_UPTIME_RAW`) | idem macOS | non vérifié | `quanta` par l'horloge de la page ; origine propre à chaque fil du navigateur, à corriger en P8b (§3.16 point 8) | — | mesuré sur macOS (aucun recul entre fils, DEC-228) ; le test entre fils joue sur la CI des trois systèmes |
| chronomètre d'un fil, `ThreadStopwatch` (amendement 3) | compteur du processeur par `quanta` (`rdtsc`) si le compteur est invariant et `rdtscp` présent, sinon l'horloge du système (`src/detection.rs`) | non vérifié | idem Windows sur x86-64 ; compteur `cntvct_el0` sur ARM | compteur `cntvct_el0` | idem Android | l'horloge du système : `quanta` n'y lit pas le registre (`src/detection.rs`) | non vérifié | `quanta` par l'horloge de la page | l'horloge du système (`quanta` y retombe) | mesuré sur macOS ; durée d'étalonnage publiée par plateforme (`bench/demarrage`) |
| horloge murale | horloge du système | idem | idem | idem | idem | idem | idem | idem | — | P1 : système seulement ; sources extérieures en P9c |
| puits du profileur (T-CPU-15) | Tracy ; PIX réservé | PIX réservé | Tracy ; Perfetto réservé | Perfetto réservé | Tracy ; Instruments réservé | Instruments réservé | celui du kit, réservé | aucun (P8b) | aucun puits : coût nul | Tracy mesuré (P0) ; puits de plateforme réservés (`workspace.md` §15.17) |
| éditeur de liens (T-BUILD-4) | `lld` | celui du kit | `lld` ; `wild` en option documentée | celui du NDK | l'éditeur de liens du système | l'éditeur de liens du système | celui du kit | celui de la cible WebAssembly | — | mesuré sur macOS ; Linux conçu (`workspace.md` §15.10) |
| mémoire partagée avec la carte graphique | **rien supposé** : aucune donnée du socle n'est lue par la carte graphique ; P2 lit le fait et `frame.md` §3.9 en tire ses deux chemins | idem | idem | idem | idem | idem | idem | idem | — | — |

### 3.15 Débogage et travail en équipe : ce que le socle pose dès P1 (DEC-143 à DEC-145)

**Débogage (DEC-144, étude `etude-debug.md` §4).** Le socle ne livre aucun outil de débogage en
P1 ; il réserve leur place pour qu'aucun format ne se migre plus tard.

- **Domaines réservés** : `debug`, `inspect`, `trace`, `replay`. La liste des domaines réservés
  est celle de `commandes.md` ; ce design en dit l'appartenance : quand il existe, le module
  `debug` (marque `test`, §3.2) les possède (son domaine et trois `extra-domains`). D'ici là, une
  commande de ces domaines répond « module absent ».
- **Le débogage ne change jamais la simulation.** Rien de ce que le socle offre pour regarder
  (journal, compteurs, profileur, dessin de débogage, observation) n'écrit dans un monde. La
  preuve est un test de `frame.md` (`debug_tools_change_nothing`, §12 de `frame.md`) : une partie
  rejouée avec tous les outils de P1 allumés donne les mêmes empreintes qu'éteints.
- **Le sujet d'un enregistrement du journal** (§3.5) et **les compteurs à domaine** du profileur
  (processeur, carte graphique, mémoire, réseau, chargement ; `workspace.md` §15.17).
- **Le dessin de débogage** : la crate `t3dd_debug_draw`, nom et place réservés (§3.8). Ses
  formes sont des données écrites dans des tampons par worker, publiés au pas par le mécanisme de
  publication de `frame.md` (un canal) ; ses macros se compilent à vide sans le module `debug`, et
  `project.module.check_presence` prouve qu'aucun symbole ne reste. Elle naît avec son premier
  dessin (P3b).

**Travail en équipe (DEC-143, DEC-145, étude `etude-equipe.md` §4).**

- **`project.create` prépare le projet pour git**, d'office, et `project.vcs.generate` le refait sur
  un projet existant (le même code, qui ne change que ce qui manque : le refaire ne change rien) :
  - **fichiers ignorés** (`.gitignore`) : le dossier de build (`target/`), le cache de cuisson
    (P4 : jamais dans git, étude `etude-assets-streaming.md` §5), l'état local de chaque personne
    (le fichier d'utilisateur des réglages, que `reglages.md` §3.11 sépare des réglages partagés ;
    l'état de l'éditeur), les fichiers temporaires de l'écriture qui ne perd rien
    (`commandes.md` §3.4.1), les caches de shaders et de pipelines (P2). La liste est un réglage,
    `project.vcs.ignore_patterns` ;
  - **attributs de git** (`.gitattributes`) : fins de ligne en LF pour les textes ; les
    documents du moteur qu'un pilote sait fusionner sont rattachés à ce pilote (`merge=t3dd`, motifs
    ci-dessous) ; les **fichiers lourds** dans Git LFS et
    **verrouillables** (`filter=lfs diff=lfs merge=lfs -text lockable`), par la liste
    `project.vcs.lfs_patterns`. **Le texte n'est jamais verrouillé** (DEC-145) ;
  - **le pilote de fusion des scènes** (`scene.merge`, DEC-143, au lot de `scene.md`) inscrit
    dans la configuration locale du dépôt (`merge.t3dd.driver`, qui appelle
    `t3dd merge-driver`) ;
  - **git est appelé par son programme du système** (`project.vcs.program`, `git` par défaut),
    derrière une interface « fournisseur de versions » de `t3dd_project` (`VersionProvider`) qui
    admettra d'autres outils (P3b, P8). Pas de dépôt : `git init`. Git LFS absent : le reste se
    fait, et la réponse le dit (`project.vcs_lfs_missing`, avec la commande qui l'installe) ;
    rien n'est caché. Tout cela est une entrée-sortie d'**outil**, jamais d'un hôte en marche.
- **Noms arrêtés avec `scene.md` et `reglages.md`** : l'état local de chaque personne vit sous
  `.t3dd/`, ignoré par git ; un seul pilote de fusion, **`t3dd`**, pour les documents de scène
  (`*.scene.toml`, `*.scene/**/*.toml`) et les fichiers de réglages (`settings/**/*.toml`), écrit
  `merge=t3dd` dans `.gitattributes`, avec `eol=lf` ; `project.validate` (défini par `commandes.md`)
  refuse un fichier qui garde une table `merge_conflict` laissée par le pilote.
- **Fichiers du projet faciles à fusionner** : `project.module.add` et `project.module.remove`
  rangent les dépendances de module du manifeste du jeu dans l'ordre des noms, une par ligne ;
  `engine_modules.rs` est généré dans un ordre fixe, et après une fusion git,
  `project.module.check` dit s'il faut le régénérer (`project.module.generate`) au lieu de
  résoudre un conflit à la main.
- **Identité d'un asset indépendante de son chemin** (T-IO-3, MUST, P1 et P4 ; DEC-145) : la forme
  est **arrêtée**, comme au §3.3 : `AssetId(u128)` dans `t3dd_base`, écrit en P1 (lot L1), forme
  textuelle de 32 chiffres hexadécimaux, réexporté par `t3dd_ecs::identity` ; `scene.md` fige les liens
  d'un document vers un asset sur cet identifiant. Sa création (128 bits tirés au hasard, collision
  testée) est à l'outil (`t3dd_project`, P4), jamais dans une frame ; **seul son rangement** (fichier
  d'accompagnement ou index central) reste à trancher avec l'architecte de P4. Cela tient DEC-145 et
  T-IO-3 parce que le lien ne nomme que l'identifiant, jamais le chemin ni l'endroit où il est rangé :
  déplacer ou renommer un asset ne casse aucun lien, deux personnes qui créent des assets en parallèle
  sur leurs branches n'entrent pas en collision, et le choix du rangement par P4 ne change ni la valeur
  ni la forme des liens.

### 3.16 Troisième passe : le repère de la caméra, le tirage à compteur, l'interface, les effets, le monde, le code de jeu (DEC-185 à DEC-206)

Sources : les études verrouillées de l'audio, de l'interface en jeu, des grands mondes, des effets
visuels et du code de jeu (DEC-185 à DEC-206) ; les lignes T-AUD, T-UI, T-MON, T-EFX et T-JEU de
`docs/regles/03-techniques-de-pointe.md`. **P1 prévoit, il ne code pas les chantiers suivants** : ce
qui suit est ce que le socle offre pour que P3, P6, P6b, P6c, P7 et P9 n'aient rien à casser. Chaque
point dit ce qu'il coûte quand le module qui s'en sert est absent.

**1. Un seul passage vers le repère de la caméra (T-MON-1, T-MON-2).** Les positions restent en `f64`
absolues, sans origine mobile. Côté processeur, les matrices sont **en double** : `WorldAffine`, une
partie linéaire 3×3 en `f64` et une origine `WorldPosition`, se compose en `f64`. La **seule**
réduction vers `f32` est écrite une fois, dans `t3dd_math` : `camera_relative(&WorldAffine, camera)`
rend l'`Affine` en `f32` relative à la caméra, et `WorldPosition::relative_to` est le même calcul pour
un point. Les champs de `WorldPosition` et de `WorldAffine` sont privés : aucun autre chemin ne sort un
`f32` d'une position du monde, et le compilateur le tient. L'origine flottante, que DEC-198 garde en
option mesurée pour les appareils modestes, ne change que la position soustraite : la même fonction la
sert (P6). Ce qui reste en repère monde sur la carte graphique (ombres lointaines, brouillard, océan,
par décalage de cellule en entiers) est l'affaire de P3, P3c et P6. Test `camera_relative_error_bounded`
(L2) : à 10, 100, 1 000 et 6 400 km de l'origine, l'erreur de position relative reste sous un ulp de
`f32` de la distance à la caméra. Coût sans grand monde : aucun ; c'est le passage que tout rendu
fait déjà.

**2. Un seul générateur aléatoire, à compteur, identique partout (T-ECS-6, T-MON-7, T-EFX-25,
T-NON-37).** Le tirage de l'ECS (`Random::draw`, `ecs.md` §3.17), celui des effets (graine de l'effet,
indice de naissance) et celui de la génération des mondes (graine, clé de cellule, règle, indice) sont
**la même fonction**, écrite à un seul endroit, `t3dd_math::draw` :
- **la fonction** : Philox 4×32 à 10 tours (Salmon, Moraes, Dror, Shaw, « Parallel Random Numbers: As
  Easy as 1, 2, 3 », SC11, https://www.thesalmons.org/john/random123/), une clé de 64 bits, un compteur
  de 128 bits, quatre mots de 32 bits en sortie. Elle n'a **aucun état** et n'emploie que des opérations
  entières (produits 32 × 32 → 64 bits, ou exclusif, additions) : les mêmes bits sur x86-64, arm64 et
  WebAssembly, sans l'option `deterministic`. Les conversions vers `[0, 1)` (`unit_f32` sur 24 bits,
  `unit_f64` sur 53 bits) sont exactes. Une grandeur transcendante tirée d'un aléa passe par le seul
  chemin de `t3dd_math` (DEC-154, §3.12) ;
- **la clé de 64 bits tirée de `WorldSeed` (128 bits)** : `key_from_seed(seed)` rend les deux premiers
  mots de `block(haut de la graine, bas de la graine)`, la moitié haute en clé, la moitié basse en
  compteur ; les 128 bits comptent, la clé se calcule **une fois** par monde, à sa création, et ne
  s'écrit nulle part (elle se recalcule de `WorldSeed`) ;
- **les usages**, dont chacun bâtit son compteur sans rien ajouter à la fonction : l'ECS (clé tirée de
  `WorldSeed` par `key_from_seed`, compteur = clé de l'entité, pas, rang) ; les effets (clé = graine de l'effet, compteur =
  indice de naissance ; graine d'un enfant = `child_key(parent, indice stable)`, un mélange par un bloc de Philox depuis
  l'amendement 6, au lieu de la somme que disait T-EFX-25) ; la génération (clé = `key_from_seed(WorldSeed)`, compteur = empreinte de la clé de cellule, règle,
  indice). L'identité d'un objet généré, une empreinte de ces mêmes valeurs, est `generated_id` d'`ecs.md`
  §3.22.4 (T-MON-7) ;
- **la carte graphique** : P6b écrit la même fonction dans ses shaders, et son test la compare à
  celle-ci, valeur par valeur ; aucun générateur à état partagé dans un shader (T-NON-37) ;
- **pas de `rand` pour la génération** : aucune crate du moteur ne tire son aléa d'une bibliothèque à
  état ; un banc peut s'en servir, hors du moteur ;
- **les tests** : `counter_random_matches_fixture` (L2, déjà écrit à la première passe) prend pour
  valeurs figées celles de référence publiées par les auteurs de la fonction (fichier `tests/kat_vectors` de Random123,
  https://github.com/DEShawResearch/random123, les lignes `philox4x32 10`, lues le 2026-11-18) ;
  l'étape `xarch-identity` de `core-LT7` le joue sur arm64, x86-64 et `wasm32-wasip1`.
  `counter_draw_order_independent` (L2) : les mêmes tirages quel que soit l'ordre et le nombre de
  threads. Coût d'un tirage publié par la série « tirage » de `bench/maths-enveloppe` (`core-L9`)
  `[à mesurer]`. Coût sans module qui tire : aucun, c'est une fonction.

**3. Les modules de l'interface, des effets, du monde et du code de jeu (DEC-101).** Leurs noms sont
réservés au §3.2 : `ui`, `ui_text`, `ui_access` (pris par défaut, P3b), `ui_debug`, `ui_vector`
(au choix) ; `effects`, `effects_render` (pris par défaut, jamais sur l'hôte `server`, T-EFX-27),
`effects_tools` (l'éditeur) ; `world`, `world_gen`, `geo` ; `camera`, `save` (pris par défaut,
DEC-205), `inventory`, `dialogue`, `quest`, `ability` (au choix) ; `code_reload` (jamais livré). Les
domaines `ui`, `effects`, `input`, `water`, `traffic` et `editor` rejoignent la liste alignée avec
`commandes.md` ; `world` reste au socle et cède cinq sous-domaines au module `world` (§3.2). **L'arène de
l'étape d'interface** : l'étape « interface » de la frame (`frame.md` §3.17) reçoit les arènes de tâche
des workers qui la font tourner, au contrat du §6.1, remises à zéro à la fin de l'étape ; rien de neuf
dans le socle, et rien n'est réservé quand `ui` est absent.

**4. La file sans attente un-à-un, des deux côtés (T-AUD-2).** Elle est déjà au socle : `SpscRing<T>`
sur `rtrb` 0.4.1 (§3.4, §3.13 ; dernière version publiée, le 2026-10-25, API de crates.io lue le
2026-11-18). Le module du son (P6b) en ouvre deux, une dans chaque sens, pour de petites structures
copiables : **le fil audio ne détruit jamais ce qu'il a reçu**, il le rend par la file du retour, et
c'est le fil du jeu qui libère. Test `spsc_round_trip_returns_ownership` (L4) : aucune allocation ni
verrou dans le consommateur, tout ce qui part revient.

**5. Le code de jeu qui se recharge, préparé dans le contrat des modules (T-JEU-3, T-JEU-6,
DEC-203).** Le rechargeur est à P7 ; P1 pose le contrat pour qu'il n'ait rien à casser :
- **`stop` rend tout.** L'hôte des modules tient pour chaque module la liste de ce que son `install`
  a inscrit : systèmes, ressources, nœuds de graphe, voies, minuteries, abonnements aux commandes,
  services. Après `stop`, il vérifie que la liste est vide ; ce qui reste, il le retire lui-même et le
  dit (`module.stop_left_over`, avec la sorte et le nombre). Test `module_restart_leaves_nothing` (L6) :
  cent arrêts et reprises d'un module témoin, rien ne reste ;
- **`declare` est rejouable à chaud** : il est pur (§4) et rend une valeur privée. Test
  `declare_replays_identically` (L6) ;
- **le descripteur** dit si le module est rechargeable (`reloadable`, clé du manifeste, §3.6), sur
  quelles plateformes (`platforms`, déjà) et avec quelle **empreinte de chargement** (`LoadFingerprint` :
  version du compilateur, options de build, empreinte du catalogue d'API du module), que la liste des
  modules générée calcule. `check_load_fingerprint` refuse un module d'empreinte différente avec une
  raison lisible (`module.fingerprint_mismatch`, qui nomme le champ). Test
  `load_fingerprint_mismatch_refused_readably` (L6). Le jeu livré est statique : `reloadable` y est
  ignoré et aucun rechargeur n'y entre (T-NON-42) ;
- **la crate-frontière du rechargement** n'est pas inscrite avant le dossier de DEC-086, qui ne se fait
  qu'après le banc `prep-recharge-code` (DEC-203) ; si le correctif binaire (`subsecond`, 0.7.10,
  MIT OR Apache-2.0) gagne, son `unsafe` reste dans la dépendance publiée, sans crate-frontière à nous
  (T-JEU-2, §10).
Coût sans rechargeur : la liste tenue par l'hôte vit hors des frames (à l'installation et à l'arrêt) ;
l'empreinte est une constante de la liste générée.

**6. Les extensions de l'éditeur : deux types au socle (DEC-209, étude `etude-editeur.md` §2.15 et §5).**
L'éditeur et ses extensions sont à P3b et P8 ; P1 pose les deux types qu'ils nommeront, dans
`t3dd_base`, pour que le manifeste d'une extension, le registre et l'éditeur parlent la même langue :
- **`ExtensionApiRange`** : la plage de versions de l'interface d'extension qu'une extension accepte
  (`min` incluse, `max` exclue, chacune `ExtensionApiVersion { major, minor }`) ; l'interface est tirée
  du registre de commandes et versionnée avec l'éditeur ; une extension hors de la plage est refusée
  avec la version attendue (`base.extension_api_out_of_range`) ;
- **`ExtensionTrust`** : `TrustedRust` (l'extension du studio, compilée avec l'éditeur, un module au
  sens de DEC-101) ou `IsolatedWasm` (l'extension d'un tiers, en WebAssembly, derrière notre interface,
  avec ses limites lisibles par commande, comme les mods de T-JEU-10). Les **droits** qu'une extension
  isolée demande sont les niveaux d'accès par classe d'effet de `commandes.md` (lecture seule,
  annulable, confirmation, destructrice) : aucun troisième système de droits ;
- forme textuelle stable (`1.4..2.0`, `trusted_rust`, `isolated_wasm`), test
  `extension_types_text_stable` (L1). Coût sans éditeur : deux petits types, jamais lus.

**L'éditeur complet n'entre jamais dans un jeu livré (DEC-207).** Ce n'est pas un module d'un jeu :
c'est l'hôte `editor`, un autre programme. Dans un jeu, seule une **vue de débogage en lecture seule**
peut rester, dans le module `debug` (domaine `inspect`, marque `test` : présente dans la sortie
« test », absente de la sortie « production », §3.2). Le contrôle des hôtes (`dev.crate_graph.check`)
refuse qu'une crate d'hôte `editor` seulement soit dépendance d'un jeu.

**7. La panique d'un système et le profil du jeu livré (DEC-204, T-JEU-8, T-BUILD-1 amendé).** La
frontière qui attrape est celle de chaque nœud de système, dans l'ordonnanceur (`ordonnanceur.md`
§3.24) ; le profil `game-release`, qui compile le jeu livré avec le déroulement (`panic = "unwind"`),
est dans le `Cargo.toml` racine (`workspace.md` §15.18, écrit par `core-L0`). Le socle n'ajoute rien
d'autre : ses structures rendent leurs ressources par `Drop`, donc aussi pendant un déroulement.

**8. Ce que demande l'export web (DEC-211, DEC-212, DEC-215 ; étude `etude-export-web.md` §6).** L'export
web a deux chemins (DEC-215) : le **chemin 1**, principal, par Trillion3D, où seule la logique de jeu
en Rust est compilée en WebAssembly et appelle des crates du moteur ; le **chemin 2**, plus tard, notre
moteur entier dans le navigateur avec WebGPU (`export-web-webgpu.md`, P8b). P1 prépare le socle des
deux sans rien en faire payer à un jeu natif :
- **les fils viennent d'un fournisseur** : zéro fil de travail, ou une réserve de Workers, et le fil
  principal du navigateur n'attend jamais (`ordonnanceur.md` §3.24, point 6) ; le socle ne crée aucun
  fil : le vidage du journal et la lecture de la pression sont des tâches de service (§5). La façade
  publie le fait d'hôte **`host.caller_may_wait`** (booléen, faux sur le fil principal d'un
  navigateur), lu une fois au démarrage auprès du fournisseur de fils (`caller_may_block`), et le fait
  **`clock.resolution_ns`** (la résolution de l'horloge monotone, lue une fois au démarrage, qui ne
  change pas en marche ; dans un navigateur, de quelques à une centaine de microsecondes) ;
  `commandes.md` §3.18.8 s'en sert ;
- **la cible du navigateur se contrôle** : `wasm32-unknown-unknown` compile `std::time::Instant::now`,
  `std::fs` et `std::thread`, mais ils échouent ou paniquent à l'exécution (bibliothèque standard de
  Rust 1.100.0, `library/std/src/sys/time/unsupported.rs` : « time not implemented on this
  platform », lu le 2026-11-18). L'étape `web-target` (`workspace.md` §15.18) compile les crates
  centrales pour cette cible et les passe à une analyse statique qui refuse ces appels. L'horloge
  monotone y passe par `quanta` sur l'horloge de la page (§3.3) : c'est **la seule cible où
  `MonotonicClock` ne lit pas `std::time::Instant`** (amendement 3), par un `cfg` sur
  `all(target_arch = "wasm32", target_os = "unknown")`, le reste du code inchangé. Cette lecture
  n'a pas le défaut du compteur du processeur (pas de lecture de registre), mais
  `performance.now()` compte depuis **l'origine de chaque contexte** : celle d'un fil du navigateur
  est l'instant où il a été créé (https://developer.mozilla.org/en-US/docs/Web/API/Performance/timeOrigin,
  lu le 2026-11-20). Deux fils du navigateur ne peuvent donc comparer leurs instants qu'en ajoutant
  `performance.timeOrigin`. P1 ne lance aucun fil dans le navigateur ; **la variante à fils (P8b)
  fait cet ajout** (la crate `web-time` 1.1.0, MIT OR Apache-2.0, le fait, source lue dans le
  registre local le 2026-11-20 ; le choix est à P8b) ;
- **la mémoire** : la mémoire de WebAssembly **ne diminue jamais**, et sur iOS seules quelques centaines
  de Mo sont fiables (étude, §3.6). Le moteur s'y tient par deux règles qui valent partout : un
  **budget par classe d'appareil** (`memory.budget_bytes`, tiré de `memory.allowed_bytes` et plafonné
  par `memory.budget.class_cap_bytes` selon le fait `device.class`), que les pools, les caches et les
  réserves de l'ECS lisent comme limite (les octets des réserves de l'ECS comptent sous les étiquettes
  mémoire du socle, §6.5 ; `ecs.md` §3.22.8 y renvoie) ; et des **arènes réutilisées, jamais rendues** (`memory.arena.retention = keep`,
  déjà). Le fait **`memory.returns_to_system`** (booléen, publié par `t3dd_alloc` au démarrage : faux pour
  WebAssembly) dit si rendre de la mémoire au système existe ; quand il est faux, `memory.trim` de portée
  `allocator` est refusé (`memory.release_unavailable`), et `World::trim` (`ecs.md` §3.22.8) garde ses
  réserves au lieu de les rendre. Le fait **`device.class`** (choix : `desktop`, `laptop`, `console`,
  `handheld`, `tablet`, `phone`, `browser`) est lu par la façade au démarrage, ou donné par l'hôte. **Rien ne repose sur
  Memory64** : les tailles se comptent en `u64`, mais aucune structure ne suppose plus de 4 Gio
  d'adresses ;
- **le profil web** : `web-release` (`panic = "abort"`, `workspace.md` §15.18), à part de
  `game-release` ; aucune interface du socle ne dépend d'une reprise après panique, les erreurs sont des
  valeurs (§3.3) ;
- **le compilateur de nuit** (DEC-212) n'est employé que par l'outil d'export web, pour la variante à
  fils ; le socle compile en Rust stable 1.100 et n'emploie aucune fonction instable.
**Coût pour un jeu natif** : aucun dans le binaire. Le budget est une valeur dérivée de plus, lue où
la mémoire permise l'était déjà ; l'étape `web-target` ne coûte que du temps de CI. Tests
`memory_budget_follows_device_class` et `allocator_trim_refused_where_memory_never_shrinks` (L3, sur
faits fournis).

## 4. API publique

Esquisses. Les génériques des API publiques se limitent aux **conteneurs** (`Pool<T>`,
`FrameBuffer<T>`, `RetainedVec<T>`, `FastMap<K, V>`, `SeededMap<K, V>`, `BoundedQueue<T>`, `SpscRing<T>`,
`SequencedRing<R>`, `InlineVec<T, N>`) et à l'allocation typée dans une arène : un conteneur
est générique par nature ; ils sont petits et leur coût de compilation se lit dans la
mesure « socle » (§12). C'est la justification que demande D14.

```rust
// t3dd_base (std, and quanta for the stopwatch of one thread: Q-D1, revised by amendment 3)
pub struct RawHandle { /* index: u32, generation: NonZeroU32 */ }
impl RawHandle { pub fn write_text(self, out: &mut [u8; 21]) -> usize; pub fn parse(text: &str) -> Result<Self, BaseError>; }
#[macro_export] macro_rules! define_handle { ($vis:vis struct $name:ident;) => { /* newtype over RawHandle */ } }
pub struct StableId(u128);
impl StableId { pub fn write_text(self, out: &mut [u8; 33]); pub fn parse(text: &str) -> Result<Self, BaseError>; pub fn is_derived(self) -> bool; }
pub struct SessionSeed(pub u64);
impl SessionSeed {                                                     // amendment 4: its text form, 16 hexadecimal digits
    pub fn write_text(self, out: &mut [u8; SESSION_SEED_TEXT_BYTES]);
    pub fn parse(text: &str) -> Result<Self, BaseError>;               // refuses a seed whose high bit is set: `base.session_seed_not_drawn`
}
pub const SESSION_SEED_TEXT_BYTES: usize = 16;
pub struct IdSource { /* seed, next: plain values */ }
impl IdSource {
    pub const fn new(seed: SessionSeed, next: u64) -> Result<Self, BaseError>; // amendment 4: refuses a seed that is not drawn (high bit set), `base.session_seed_not_drawn`
    pub fn next(&mut self) -> StableId;
    pub fn split(&mut self, count: u64) -> IdSource;                  // disjoint range, deterministic
    pub fn state(&self) -> (SessionSeed, u64);                        // saved with a session or a script
}
pub struct SessionCounter { /* single owner, no atomics */ }
pub struct Nanos(pub u64);  pub struct NanoDuration(pub u64);
pub struct FrameIndex(pub u64);  pub struct TickIndex(pub u64);
pub struct TrackId(u16);                                               // meaning and allocation: frame.md
pub struct UtcTime(pub i64);                                           // audit only, never for ordering, never in a frame
pub struct UtcClock;  impl UtcClock { pub fn now() -> UtcTime; }
// second pass, DEC-181 (§3.13)
pub struct Rate { num: u32, den: NonZeroU32 }                          // always reduced; "120" or "24000/1001"
impl Rate {
    pub fn new(num: u32, den: u32) -> Result<Self, BaseError>;         // reduces; zero and a period under 1 ns refused
    pub const fn whole(hz: u32) -> Self;                               // den = 1: the integer path, unchanged cost; hz above 1e9 fails a const assertion
    pub fn instant_ns(self, index: u64) -> u128;                       // floor(index * 1e9 * den / num), exact
    pub fn index_at_ns(self, ns: u64) -> u64;                          // last image starting at or before ns: floor(((ns + 1) * num - 1) / (1e9 * den))
    pub fn write_text(self, out: &mut [u8; 21]) -> usize; pub fn parse(text: &str) -> Result<Self, BaseError>; // decimals refused, hint given
}
pub struct RationalTime { pub value: i64, pub rate: Rate }               // compared across rates exactly (i128 cross product)
pub enum Rounding { Floor, Nearest, Ceil }
impl RationalTime { pub fn rescale(self, to: Rate, rounding: Rounding) -> RationalTime; pub fn to_ns_floor(self) -> i128; }
pub struct TimecodeFormat { pub rate: Rate, pub drop_frame: bool }      // drop_frame only at 30000/1001 and 60000/1001
pub struct Timecode { pub hours: u8, pub minutes: u8, pub seconds: u8, pub frames: u16 }
impl Timecode {
    pub fn from_index(index: u64, format: TimecodeFormat) -> Result<(Timecode, u32 /* days */), BaseError>;
    pub fn to_index(self, format: TimecodeFormat) -> Result<u64, BaseError>;   // skipped numbers refused
}
pub enum TimeScale { Utc, Tai }
pub enum WallSource { System, Ptp, Timecode, Given }
pub struct WallTime { pub since_unix_ns: i64, pub scale: TimeScale, pub source: WallSource, pub uncertainty_ns: u32, pub at: Nanos }
pub struct WallClock;  impl WallClock { pub fn sample(clock: &MonotonicClock) -> WallTime; }   // never in a frame
impl WallTime { pub fn utc(self) -> Option<UtcTime>; }
pub enum ColorSpace { Srgb, LinearSrgb, DisplayP3, LinearDisplayP3, Rec2020Linear, Rec2100Pq, Rec2100Hlg, AcesCg, Aces20651, CieXyzD65, Named(NameKey) } // labels, no math
// third pass (DEC-209, §3.16 point 7): editor extensions
pub struct ExtensionApiVersion { pub major: u16, pub minor: u16 }
pub struct ExtensionApiRange { pub min: ExtensionApiVersion, pub max_exclusive: ExtensionApiVersion }   // text: `1.4..2.0`
pub enum ExtensionTrust { TrustedRust, IsolatedWasm }                  // rights of an isolated one: commandes.md access levels per effect class
pub struct AssetId(u128);  impl AssetId { pub fn write_text(self, out: &mut [u8; 32]); pub fn parse(text: &str) -> Result<Self, BaseError>; }   // re-exported by t3dd_ecs::identity
pub enum PhotometricUnit { LuminousFlux /* lm */, LuminousIntensity /* cd */, Illuminance /* lx */, Luminance /* nit */, Exposure /* ev100 */ }
pub struct NameKey { len: u8, bytes: [u8; 31] }   // 32 bytes; [a-z][a-z0-9_]*, 1..=31 bytes; refused otherwise (base.name_key_invalid)
impl NameKey { pub fn new(text: &str) -> Result<Self, BaseError>; pub fn as_str(&self) -> &str; }
// amendment 3 (DEC-228, §3.3): two clocks
pub struct MonotonicClock { origin: std::time::Instant }               // Copy, Send, Sync; quanta's page clock under cfg(all(wasm32, target_os = "unknown")) only (§3.16 point 8)
impl MonotonicClock { pub fn start() -> Self; pub fn now(&self) -> Nanos; }   // Nanos since `origin`; never lower than a reading published earlier by any thread; ~17 ns
pub struct ThreadStopwatch { started: quanta::Instant, _one_thread: PhantomData<Rc<()>> }   // neither Send nor Sync: its readings never meet another thread's
impl ThreadStopwatch {
    pub fn calibrate();                                                // quanta's one calibration per process; the facade's first step (§3.7), never in a frame
    pub fn start() -> Self;                                            // one counter reading, ~1.3 ns
    pub fn elapsed(&self) -> NanoDuration;                             // since `start` or the last `lap`; saturates at zero; never an instant
    pub fn lap(&mut self) -> NanoDuration;                             // `elapsed`, then restarts from this same reading
}
pub struct ErrorCode(&'static str);                                    // snake_case, domain-prefixed
#[macro_export] macro_rules! error_code { ($name:ident = $text:literal) => { /* static ErrorCode */ } }
pub trait HasErrorCode: Copy { fn code(&self) -> ErrorCode; }        // hot-path errors: no allocation
// amendment 2 (§3.3): encoded arguments, messages, the engine error, the field path
pub struct EncodedArgs { kinds: u64, slots: [u8; 96] }                 // 104 bytes, 12 slots of 8 bytes, a 4-bit kind per slot; the log's
pub struct MessageArgs { kinds: u32, slots: [u8; 48] }                 // 52 bytes, 6 slots; an error's
pub enum ArgKind { Empty, Unsigned, Signed, Float, Bool, Handle, Name, Wide, Duration, Instant, Tick, Text, Continuation, StableId, Float32 } // amendment 4: StableId (13), Float32 (14); Wide is written as an AssetId
pub struct ArgWriter<'a> { /* over the kinds and slots of either buffer; never allocates */ }
impl ArgWriter<'_> {
    pub fn unsigned(&mut self, v: u64); pub fn signed(&mut self, v: i64); pub fn float(&mut self, v: f64);
    pub fn bool(&mut self, v: bool); pub fn handle(&mut self, v: RawHandle); pub fn name(&mut self, raw: u32);
    pub fn wide(&mut self, v: u128); pub fn duration(&mut self, v: NanoDuration); pub fn instant(&mut self, v: Nanos);
    pub fn tick(&mut self, v: TickIndex);
    pub fn float32(&mut self, v: f32); pub fn stable_id(&mut self, v: StableId); // amendment 4
    pub fn text(&mut self, v: &str);                                   // copied; cut at a char boundary, marked truncated; leaves a slot to each value after it
    pub fn write_all(&mut self, values: &[&dyn EncodeArg]);            // amendment 4: the one writer of a message's values; a value encoded as zero or several is dropped; after a dropped value nothing is written
}
pub trait EncodeArg {                                                  // implemented by each crate for its own types
    fn encode(&self, out: &mut ArgWriter<'_>);                         // exactly one value per call (amendment 4)
    fn slots(&self) -> usize { 1 }                                     // amendment 5: 2 for a value written by `wide` or `stable_id`; a type that writes one must say so
}
pub struct ArgsView<'a> { /* kinds + slots, read-only, no reference inside */ }
pub enum ArgValue<'a> { Unsigned(u64), Signed(i64), Float(f64), Bool(bool), Handle(RawHandle), Name(u32), Wide(u128),
                        Duration(NanoDuration), Instant(Nanos), Tick(TickIndex), Text { text: &'a str, truncated: bool } }
impl<'a> ArgsView<'a> { pub fn values(&self) -> impl Iterator<Item = ArgValue<'a>>; }
pub trait NameLookup { fn name_text(&self, raw: u32) -> Option<&str>; }          // given by the surface (t3dd_collections behind it)
pub fn write_formatted(template: &str, names: &[&str], args: ArgsView<'_>, lookup: &dyn NameLookup,
                       out: &mut dyn core::fmt::Write) -> core::fmt::Result;     // `{}` positional (log) or `{name}` (messages)
pub struct MessageTemplate {                                            // a `static`, made by `message!`
    pub text: &'static str, pub names: &'static [&'static str],         // names checked against `text` by a const assertion
    pub hint: Option<&'static str>, pub hint_command: Option<&'static str>,
}
#[macro_export] macro_rules! message { ($text:literal $(, $name:ident = $value:expr)* $(; hint = $hint:literal)? $(; hint_command = $cmd:literal)?) => { /* ErrorMessage::Encoded */ } }
pub enum ErrorMessage {
    Encoded { template: &'static MessageTemplate, args: MessageArgs }, // no allocation: anywhere, the frame included
    Built(Box<BuiltMessage>),                                          // off the frame only: a text already made
}
pub struct BuiltMessage { pub template: &'static MessageTemplate, pub text: String,
                          pub details: Vec<(&'static str, BuiltDetail)> }   // e.g. the near names of an unknown command
pub enum BuiltDetail { Unsigned(u64), Signed(i64), Float(f64), Bool(bool), Text(String), Texts(Vec<String>) }
pub struct EngineError { pub code: ErrorCode, pub message: ErrorMessage, pub field: FieldPath, pub retryable: bool }
// size_of::<EngineError>() <= 120 (clippy's large-error threshold is 128): test engine_error_fits_under_the_large_error_threshold
// details = the named values of the message (or BuiltMessage::details); hint, hint_command = those of its template
pub const FIELD_PATH_BYTES: usize = 31;                                 // structural invariant (rule 4): the size of a type
pub struct FieldPath { len_and_truncated: u8, bytes: [u8; FIELD_PATH_BYTES] }   // 32 bytes; ranks as variable-length integers
impl FieldPath {
    pub const EMPTY: Self;                                              // no field: the value as a whole
    pub fn push(&mut self, rank: u32) -> Result<(), FieldPathFull>;    // at least 6 ranks of any size, up to 31 under 128
    pub fn pop(&mut self) -> Option<u32>; pub fn steps(&self) -> impl Iterator<Item = u32> + '_;
    pub fn is_truncated(&self) -> bool; pub fn write_ranks(&self, out: &mut dyn core::fmt::Write) -> core::fmt::Result;   // `#2/0/5`
}                                                                       // meaning of each rank: t3dd_reflect (ecs.md §3.14), which re-exports it
pub enum TransferCurve { Linear, Srgb, Pq, Hlg }                        // the only name of the curves; maths in t3dd_math::color::TransferMath

// t3dd_math (no library type in any public signature)
#[repr(C)] pub struct Vec3 { pub x: f32, pub y: f32, pub z: f32 }      // stored form: components, documents
#[repr(C)] pub struct Quat { pub x: f32, pub y: f32, pub z: f32, pub w: f32 }
#[repr(transparent)] pub struct Vec3A(/* private: the library's aligned vector */);   // operation form
#[repr(transparent)] pub struct Affine(/* private */);
impl Vec3 { pub fn to_aligned(self) -> Vec3A; }                         // #[inline]
impl Vec3A { pub fn dot(self, other: Self) -> f32; pub fn store(self) -> Vec3; /* grows on demand */ }
pub struct WorldPosition(/* private: f64 x3 */);
impl WorldPosition {
    pub fn from_array(xyz: [f64; 3]) -> Self;  pub fn to_array(self) -> [f64; 3];   // reflection, scene (ecs.md)
    pub fn relative_to(self, origin: WorldPosition) -> Vec3;
    pub fn offset_rotated(self, rotation: Quat, local: Vec3) -> WorldPosition;      // propagation, in f64 (ecs.md)
}
impl Vec3 { pub fn from_array(v: [f32; 3]) -> Self; pub fn to_array(self) -> [f32; 3]; }   // public fields too
impl Quat { pub fn from_array(v: [f32; 4]) -> Self; pub fn to_array(self) -> [f32; 4]; }
#[repr(C)] pub struct Mat3 { pub x_axis: Vec3, pub y_axis: Vec3, pub z_axis: Vec3 }   // f32: rotation, scale and shear (ecs.md)
impl Mat3 { pub fn from_cols_array(m: [f32; 9]) -> Self; pub fn to_cols_array(self) -> [f32; 9]; }
impl WorldPosition { pub fn offset_linear(self, linear: Mat3, local: Vec3) -> WorldPosition; }   // affine placement, sum in f64
// third pass (T-MON-2): CPU-side matrices in double, one reduction to f32 (§3.16, point 1)
pub struct WorldAffine { /* private: f64 3x3 linear part + WorldPosition origin */ }
impl WorldAffine { pub fn from_parts(linear: [f64; 9], origin: WorldPosition) -> Self; pub fn then(&self, next: &WorldAffine) -> WorldAffine; }
pub fn camera_relative(world: &WorldAffine, camera: WorldPosition) -> Affine;   // the only exit from f64 world space to f32
// third pass (T-ECS-6, T-MON-7, T-EFX-25): the one counter-based generator (§3.16, point 2)
pub mod draw {
    pub fn block(key: u64, counter: u128) -> [u32; 4];                  // Philox 4x32, 10 rounds: integer ops only, same bits everywhere
    pub fn word(key: u64, stream: u64, index: u64) -> u64;               // block(key, (stream << 64) | index), two words
    pub fn unit_f32(bits: u32) -> f32;  pub fn unit_f64(bits: u64) -> f64;   // exact: top 24 / 53 bits to [0, 1)
    pub fn child_key(parent: u64, index: u64) -> u64;                    // T-EFX-25; amendment 6: mixed by one Philox block, no overlap
    pub fn key_from_seed(seed: u128) -> u64;                             // block(seed >> 64, seed & lo) words 0..2: once per world, never stored
}
pub struct Aabb { pub min: Vec3, pub max: Vec3 }  pub struct Sphere;  pub struct Ray;  pub struct Plane;  pub struct Frustum;
pub mod lanes { pub fn transform_points(m: &Affine, points: &[Vec3], out: &mut [Vec3]); /* one entry per hot loop family */ }
pub mod projection { pub fn perspective_infinite_reverse(fov_y: f32, aspect: f32, near: f32) -> Mat4; }   // right-handed, y up, looking to -z, depth 1 (near) to 0 (infinity), §3.11.2
pub mod color {                                                         // amendment 2: the name is t3dd_base's
    pub use t3dd_base::TransferCurve;
    pub trait TransferMath { fn encode(self, linear: f32) -> f32; fn decode(self, encoded: f32) -> f32; }   // implemented for TransferCurve
}
// under the option `deterministic`: transcendental functions through the `libm` crate (glam's `libm` option, and direct calls)
// no `exact` module: bit-equality with the web engine is handled at export (§3.11.4)

// t3dd_alloc
#[macro_export] macro_rules! install_engine_allocator { ($choice:ident) => { /* auto | mimalloc | mimalloc_v2 | system: #[global_allocator] static …; auto: cfg(target_os) */ } }
// second pass, DEC-153: install_engine_allocator!(auto | mimalloc | mimalloc_v2 | system): the generated module list passes
// the project's `memory.allocator` choice for the target; `auto` expands to a cfg(target_os) choice:
// the system allocator on iOS, iPadOS and Android, mimalloc elsewhere (§6.7);
// mimalloc_v2 (DEC-223, point C-M3): the same crate with its `v2` option, through the option
// `mimalloc-v2` of t3dd_alloc that the generated list turns on; one allocator per process
pub struct DirectBuffer<T: bytemuck::Pod> { /* memmap2::MmapMut, anonymous; returned to the system on drop or trim (§6.7) */ }
impl<T: bytemuck::Pod> DirectBuffer<T> { pub fn new(account: MemoryAccount, len: usize) -> std::io::Result<Self>; pub fn as_mut_slice(&mut self) -> &mut [T]; }
pub struct MemoryAccount(u16);                                         // a declared memory tag
pub struct TaskScratch<'t> { /* a borrow of the arena of the worker running the task */ }
impl<'t> TaskScratch<'t> {
    pub fn alloc<T>(&self, value: T) -> &'t mut T;                    // valid for the task only
    pub fn alloc_slice_fill_copy<T: Copy>(&self, len: usize, value: T) -> &'t mut [T];
    pub fn vec<T>(&self) -> ScratchVec<'t, T>;
}
pub struct WorkerArena { /* owned by a worker loop: bumpalo::Bump + its tag and high-water mark */ }
impl WorkerArena {
    pub fn new(account: MemoryAccount, initial_bytes: usize) -> Self;
    pub fn lend(&self) -> TaskScratch<'_>;
    pub fn end_stage(&mut self, trim: Option<TrimScope>) -> ArenaStageReport;   // reset, &mut: no borrow alive
}
pub struct FrameBuffer<T> { /* Vec<T>, capacity kept */ }
impl<T> FrameBuffer<T> {
    pub fn new(account: MemoryAccount, reserved: usize) -> Self;
    pub fn push(&mut self, value: T);                                 // grows only past the high-water mark
    pub fn recycle(&mut self);                                        // len = 0, capacity kept: the only "empty"
    pub fn release_capacity(&mut self, keep: usize) -> usize;         // called by a module's `trim` step only
}
pub type RetainedVec<T> = FrameBuffer<T>;                              // same contract, durable owner
pub struct Pool<T> { /* Blocks: fixed-size blocks of slots, a small table of blocks that only grows; Flat: one array, capacity fixed at creation */ }
pub struct PoolLimits { pub layout: PoolLayout, pub slots_per_block: u32, pub initial_blocks: u32, pub max_blocks: u32, pub overflow: PoolOverflow }   // from the owner's settings
pub enum PoolLayout { Blocks, Flat }                                   // Flat: capacity = initial_blocks × slots_per_block, reserved at creation, Refuse only (Q-C2)
impl<T> Pool<T> {
    pub fn new(account: MemoryAccount, limits: PoolLimits) -> Result<Self, PoolLimitsError>;   // Flat with GrowAndReport: `memory.pool_layout_needs_refuse`, never corrected silently
    pub fn set_limits(&mut self, max_blocks: u32, overflow: PoolOverflow) -> Result<(), PoolLimitsError>;   // at `settings_changed`; never shrinks below live blocks; Flat with GrowAndReport: `memory.pool_layout_needs_refuse`, the limits unchanged (amendment 24 point 35)
    pub fn insert(&mut self, value: T) -> Result<RawHandle, PoolFull>;
    pub fn get(&self, handle: RawHandle) -> Option<&T>;
    pub fn get_mut(&mut self, handle: RawHandle) -> Option<&mut T>;
    pub fn remove(&mut self, handle: RawHandle) -> Option<T>;
    pub fn iter(&self) -> impl Iterator<Item = (RawHandle, &T)>;
    pub fn release_free_blocks(&mut self) -> usize;                   // `trim` step only; generations kept
}
pub enum PoolOverflow { Refuse, GrowAndReport }                        // Refuse: never grows after creation; GrowAndReport: grows up to max_blocks
pub struct CacheAligned<T>(pub T);                                     // #[repr(align(128))]
pub enum MemoryPressure { Normal, Warning, Critical }
pub enum TrimScope { Arenas, Pools, Buffers, All, Allocator }          // Allocator: the nudge (question 11 (a), DEC-129), written by L3; refused (`memory.release_unavailable`) while `memory.release.on = never` (the default until the measure, point C-M4) or where memory never returns to the system
pub fn pressure() -> MemoryPressure;                                   // one relaxed atomic load: simulated if set, else read
pub fn simulate_pressure(level: Option<MemoryPressure>);              // the single override; both commands of §9 land here
pub fn trim_requested_epoch() -> u64;                                  // read once per stage by each worker
pub struct MemoryStatus { /* resident, allocator report, per tag, arenas, pools; footprint: unavailable (§6.4) */ }
pub struct MachineMemoryFacts {
    pub page_bytes: u32, pub cache_line_bytes: u32, pub total_bytes: u64, pub allowed_bytes: u64,
    pub how_read: FactOrigins,                                          // read, fallback (and why) or given, per fact
}
pub fn read_machine_memory_facts() -> MachineMemoryFacts;            // once, at start; passed to read_topology
pub fn read_memory_allowance() -> u64;                                // re-read at the pressure interval, service task
#[cfg(feature = "counting")] pub mod counting { /* install_counting_allocator!, AllocationWindow */ }

// t3dd_collections
pub type FastMap<K, V> = hashbrown::HashMap<K, V, FastHash>;           // FastHash = rustc_hash::FxBuildHasher (Q-F1)
pub type SeededMap<K, V> = hashbrown::HashMap<K, V, SeededHash>;       // SeededHash = foldhash with an explicit seed: keys chosen outside the process
pub fn install_hash_seed(seed: u64);                                   // once, by the facade at start, from system entropy (getrandom)
// tables facing an attacker on the network: std's SipHash RandomState (§3.4)
pub struct NameId(u32);
pub fn intern(text: &str) -> Result<NameId, NameError>;                // never in a frame
pub fn name_text(id: NameId) -> &'static str;                         // lock-free read
pub fn find_name(text: &str) -> Option<NameId>;                       // lookup without interning (`name.get`)
pub struct BoundedQueue<T> { /* crossbeam ArrayQueue */ }
pub struct SpscRing<T> { /* rtrb: the pushing end */ }               // amendment 10: SpscRing::new(capacity) -> (SpscRing<T>, SpscConsumer<T>)
pub struct SpscConsumer<T> { /* rtrb: the receiving end */ }        // each end goes to its own thread, no unsafe
pub trait FixedRecord: Copy { const WORDS: usize; type Words: Copy + AsMut<[u64]>; const EMPTY_WORDS: Self::Words; fn to_words(&self, out: &mut [u64]); fn from_words(words: &[u64]) -> Self; }   // amendment 24 points 32 and 36: a record carries its buffer; SequencedRing::new refuses at compile time a buffer that has not WORDS words
pub struct SequencedRing<R: FixedRecord> { /* one writer, lock-free numbered reads */ }
impl<R: FixedRecord> SequencedRing<R> {
    pub fn push(&mut self, record: R) -> u64;                         // returns its sequence number
    pub fn reader(&self) -> RingReader<R>;                            // amendment 10: shares the ring's memory by an Arc made once; Clone + Send, any thread reads after a number
}
pub struct BitSet { /* words in a Vec: a durable container (amendment 12) */ }  // set operations; iter() -> Ones
pub struct ContentHash(pub [u8; 32]);
pub struct ContentHasher { /* incremental, no allocation */ }
impl ContentHasher { pub fn new() -> Self; pub fn update(&mut self, piece: &[u8]); pub fn finish(self) -> ContentHash; }

// t3dd_journal
#[macro_export] macro_rules! journal { ($level:ident, $channel:expr, $fmt:literal $(, $arg:expr)*) => { /* level check first; args evaluated only if kept */ } }
pub fn register_current_thread() -> Result<(), JournalError>;             // at thread creation, outside frames
pub fn hold_idle_waker(holder: &'static str) -> Result<IdleWakerHold, JournalError>;   pub struct IdleWakerHold;   impl IdleWakerHold { pub fn set_waker(&self, waker: std::task::Waker); pub fn holder(&self) -> &'static str; }   // taken at the first step of each host's start; the waker given once the loop exists, built from frame.md's WakeHandle; released at drop (stop, a failed start, a panic): the generation moves, the waker leaves its place
pub fn set_clock(clock: MonotonicClock) -> Result<(), JournalError>;       // amendment 3: once, by the facade's first step; refused (journal.clock_already_set) after a first write
pub fn arm_idle_wake();  pub fn disarm_idle_wake();                        // by the conductor, through the facade's ServiceHooks
pub fn read_after(sequence: u64, filter: &JournalFilter, out: &mut dyn JournalSink); // formats on the reader side
// second pass: `journal!(level, channel, subject = handle, tick = tick, fmt, args)`; a marks bit says a subject is there (§3.5)
// amendment 2: a site is a `static JournalSite { level, channel, format, file, line, rank: AtomicU32 }`; the writer's record
// holds `&'static JournalSite` + EncodedArgs (128 bytes, in its SpscRing); the service, sole writer of the history, gives the
// site its rank on first sight (append-only table, boxcar) and stores 16 words: instant, rank and thread, marks, kinds, 12 slots

// t3dd_base (consistency pass, 2026-11-19): plain data shapes, no behaviour, so that t3dd_command and
// t3dd_settings (named by t3dd_module) receive them without depending on t3dd_module or on the facade
pub struct ModuleName(pub &'static str);   // the name of a module, as in the directory and the descriptors
pub enum HostKind { Game, Editor, Tool, Server }                          // what the program is built for (§3.12)
pub enum HostProfile { Development, ShippedGame, Headless }               // the launch profile; picks each module's initial state
pub struct HostSet(u8);                                                   // a bit per HostKind; `hosts` of a manifest
impl HostSet { pub const fn contains(self, host: HostKind) -> bool; pub const fn of(hosts: &[HostKind]) -> Self; }
pub struct KnownModule { pub name: ModuleName, pub extra_domains: &'static [&'static str], pub hosts: HostSet }   // one entry of the directory
// the directory of every engine module is `&'static [KnownModule]`, its only name

// t3dd_module
pub struct PresentModule {                                              // one per module linked into this game
    pub name: ModuleName, pub extra_domains: &'static [&'static str], pub requires: &'static [&'static str],
    pub hosts: HostSet, pub switch_needs_admin: bool, pub module: &'static dyn ModuleDefinition,
}
pub struct BuildMark(pub &'static str);                                // `t3dd.build_mark.v1`: modules, options, target, graph hash
pub trait ModuleDefinition: Send + Sync {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError>;      // pure: returns a private value
    fn prepare(&self, context: &PrepareContext<'_>) -> Result<Box<dyn PreparedModule>, EngineError>;  // background task, no world
}
pub trait PreparedModule: Send {
    fn install(self: Box<Self>, ctx: &mut ServiceContext<'_>, output: &mut StartOutput)
        -> Result<Box<dyn RunningModule>, EngineError>;                // exclusive node S3 of the service batch; budget: a share of the batch's budget
}
pub struct ModuleDeclarations { /* private value merged in sort order */ }
impl ModuleDeclarations {
    pub fn commands(&mut self, set: &'static CommandSet);              // commandes.md: the module's command sets
    pub fn settings(&mut self, set: &'static SettingSetDecl);          // reglages.md
    pub fn components(&mut self, set: &'static ComponentSet);          // ecs.md
    pub fn memory_account(&mut self, name: &'static str) -> MemoryAccount;
    pub fn journal_channel(&mut self, name: &'static str, default_level: JournalLevel);
}
pub struct PrepareContext<'a> { /* &SettingsRegistry (frozen, read), &Scheduler (own tasks: spawn_fixed, open_lane, arm_timer), facts; never the world */ }
pub struct StartOutput { /* systems (&'static SystemDecl), graph nodes, resources, deferred world changes, published setting sets */ }
pub struct StopContext<'a> { /* remove own systems, resources, runtime components; close lanes; disarm timers */ }
pub struct ServiceContext<'a> { /* what an exclusive node of the service batch receives: &mut of the batch's owned input (worlds of the tracks at home, lent modules) */ }
pub trait RunningModule: Send {
    fn trim(&mut self, scope: TrimScope, report: &mut TrimReport);    // S5's exclusive node, module after module: own possessions only, never the world
    fn settings_changed(&mut self, set: &'static SettingSetDecl, changed: &FieldBits,
                        values: &dyn SettingSetValue, ctx: &mut ServiceContext<'_>) {}           // reglages.md; optional
    fn stop(self: Box<Self>, context: &mut StopContext<'_>);
}
// third pass (T-JEU-3, T-JEU-6, §3.16 point 5): the load fingerprint and the stop ledger
pub struct LoadFingerprint { pub toolchain: [u8; 16], pub build_options: [u8; 16], pub api_catalog: [u8; 16] }   // computed by the generated module list
pub fn check_load_fingerprint(expected: &LoadFingerprint, found: &LoadFingerprint) -> Result<(), EngineError>;   // module.fingerprint_mismatch {field}
// PresentModule gains `reloadable: bool` and `fingerprint: LoadFingerprint`; the host keeps, per module, the ledger of what
// `install` registered and empties it after `stop` (module.stop_left_over {kind, count} for what it had to remove itself)
pub enum ModuleState { Absent, Off, On, Starting, Stopping, Blocked { capability: &'static str } }   // Blocked: second pass, DEC-142 (§3.2)
pub enum EngineRole { Solo, LocalPair, Host, Join, Server, ScriptedPlayer }   // engine.role: which tracks the facade creates (§3.12)
// t3dd_base: pub struct PlayerId(u32); impl PlayerId { pub const WORLD: Self; pub const FIRST_LOCAL: Self; }  (§3.12)
// t3dd_base: ModuleName (above) lets a lower crate (t3dd_ecs: BatchOrigin::Service) name a module without
//            depending on t3dd_module; HostKind, HostProfile, HostSet, KnownModule likewise (above)

// t3dd_engine
pub struct EngineBuilder;
impl EngineBuilder {
    pub fn new(host: HostKind, profile: HostProfile) -> Self;
    pub fn modules(self, present: &'static [&'static PresentModule], directory: &'static [KnownModule], mark: BuildMark) -> Self;
    pub fn session_seed(self, seed: SessionSeed) -> Self;              // tests, replays; else `id.session_seed`, else entropy
    pub fn start(self) -> Result<Engine, EngineError>;
}
pub struct Engine;
impl Engine { pub fn run(&mut self) -> Result<ExitReport, EngineError>; pub fn stop(self) -> ExitReport; }

// t3dd_project (tool only, never in a host) — second pass, DEC-145 (§3.15)
pub trait VersionProvider {                                             // git first, other tools later (P3b, P8)
    fn status(&self, root: &std::path::Path) -> Result<VcsStatus, EngineError>;
    fn prepare(&self, root: &std::path::Path, plan: &VcsPlan, dry_run: bool) -> Result<VcsReport, EngineError>; // idempotent
}
pub struct GitProgram { /* the system's `git`, run by std::process::Command; `project.vcs.program` */ }
```

`PrepareContext` donne des lectures des registres gelés et l'accès à l'ordonnanceur pour ses
propres tâches ; `StartOutput` et `StopContext` portent ce qu'un module inscrit ou retire.
Leurs types de détail viennent des designs concernés (ordonnanceur, ECS, commandes,
réglages) ; ce design fixe leur existence, leur place et leurs droits (§3.7).

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| Allocation et libération du tas global | tout thread | chargement, commandes, services ; jamais dans une frame en régime établi | celles de mimalloc ; aucun verrou à nous |
| Allocation dans une arène de tâche | la tâche, dans l'arène du worker qui l'exécute | pendant la tâche | aucune : l'arène appartient à la boucle du worker, qui la prête à la tâche pour sa durée |
| Remise à zéro d'une arène | la boucle du worker, entre deux tâches, au premier passage après la fin d'une étape | une fois par étape | accès exclusif du propriétaire ; une lecture atomique du numéro d'étape |
| `FrameBuffer::recycle` | le propriétaire de l'emplacement de frame (`frame.md`) | au recyclage de l'emplacement | accès exclusif |
| Compteurs d'étiquette | celui qui prend ou rend un bloc | événements de bloc seulement (froids) | une addition atomique relâchée par événement, sur un compteur aligné à 128 octets |
| Écriture du journal | tout thread inscrit | n'importe quand | l'anneau du thread : un producteur, un lecteur ; aucune donnée partagée entre écrivains |
| Vidage du journal | tâche à charge fixe de la bande `Service`, hors du lot de service, postée par le conducteur (`frame.md` §3.8, `ordonnanceur.md` §3.12) | au point de service quand un anneau est non vide ; au repos, sur le réveil d'un écrivain (§3.5) | une lecture atomique par anneau ; rien si tout est vide ; aucun minuteur |
| Lecture de la pression du système et de la mémoire permise | tâche à charge fixe de la bande `Service`, hors du lot de service | toutes les `memory.pressure.poll_interval_ms` ; au repos, intervalle multiplié par `memory.pressure.idle_backoff_factor` jusqu'à `memory.pressure.idle_poll_max_ms` | une valeur atomique publiée ; événement si elle change ; la façade pousse les faits `memory.pressure` et `memory.allowed_bytes` au registre quand ils changent |
| Vidage des caches (`memory.trim`, pression) | **nœud S5 du lot de service** (`run_graph_owned`, `frame.md` §3.8) : l'étape `trim` de chaque module en marche, sur ce qu'il possède, dans le nœud exclusif, module après module, après `World::trim` (le reste du monde) ; les magasins du monde, avant, dans un nœud parallèle par magasin (`trim_nodes(world)`, `ecs.md`) ; les arènes, par leur worker, à sa prochaine fin d'étape | sur commande, sur pression, sur réglage | accès exclusif de chaque propriétaire ; pour les arènes, un numéro de demande atomique lu une fois par étape |
| `declare` des modules | le thread de la façade, dans l'ordre du tri, avant que l'ordonnanceur existe | démarrage | valeurs privées, fusionnées dans l'ordre du tri |
| `prepare` des modules | tâches de fond sur les workers, modules d'un même rang en parallèle, hors de tout lot de pas ; au démarrage, la façade attend de façon coopérative | démarrage ; allumage, dès l'acceptation de `module.enable` | lectures des registres gelés ; valeur préparée privée ; jamais le monde |
| `install` des modules | nœud exclusif S3 du lot de service, dans l'ordre du tri | démarrage ; au point de service qui suit la fin de `prepare` | `ServiceContext` (`&mut` de l'entrée possédée du lot) ; budget : une part du budget du lot (`module.install_budget_fraction`), lui-même une fraction du pas |
| `stop`, `settings_changed` des modules | nœud exclusif S3 du lot de service ; jamais sur le thread du conducteur | sur demande, sur changement de réglage ; arrêt dans l'ordre inverse du tri | `ServiceContext` : `&mut` de l'entrée possédée du lot (mondes des pistes rentrées, modules prêtés) |
| `trim` des modules | nœud exclusif de S5, module après module | sur commande, sur pression | `&mut` de l'entrée du lot ; chaque `trim` ne touche que son module |
| Lecture de l'état d'un module | tout thread (porte des commandes) | à chaque appel | un octet atomique |
| Lecture d'un nom (`name.get`) | le thread qui traite la commande | sur commande | lecture sans verrou du texte ; recherche d'un texte sous le verrou lecteur d'un fragment, sans internement |
| Internement d'un nom | le thread qui charge ou traite une commande | jamais dans une frame | verrou lecteur-écrivain d'un fragment (hors du chemin d'une frame) |

Place dans le pipelining (D3) : rien de ce socle ne relie deux étages par une attente ; les
données qui passent d'un étage à l'autre voyagent dans les `FrameBuffer` de l'emplacement de
frame que `frame.md` fait avancer.

## 6. Mémoire

### 6.1 Une durée de vie, un type

| Durée de vie | Type | Allocateur dessous | Fin de vie | Sur le chemin chaud |
|--------------|------|--------------------|-----------|:---:|
| une tâche | `TaskScratch<'t>` : `&'t T`, `&'t [T]`, `ScratchVec<'t, T>` | l'arène (bumpalo) du worker qui exécute la tâche | remise à zéro en bloc par le worker à la fin de l'étape ; le compilateur refuse qu'une référence survive à la tâche | oui |
| une frame en vol, à travers les étages, ou jusqu'à la frontière de commandes | `FrameBuffer<T>`, porté par l'emplacement de frame ou par le producteur | tas, capacité gardée | `recycle` quand son propriétaire le réutilise : longueur à zéro, capacité gardée | oui |
| un objet du jeu | `Pool<T>` + handle typé | tas, blocs de taille fixe (§6.2) | l'emplacement retourne à la liste libre, génération + 1 | oui (insertion et retrait sans allocation tant qu'un bloc a de la place) |
| durable, chargé | types de la bibliothèque standard, `RetainedVec<T>`, `FastMap` | tas | à la destruction | **non** : interdit dans une frame en régime établi, C-2 le prouve |

**Le contrat des arènes, essai à l'appui.** Ce contrat est remis tel quel à l'architecte de
`ordonnanceur.md`. Il a été **compilé** le 2026-11-17 dans un projet d'essai hors du dépôt
(édition 2024, toolchain 1.99.1, `unsafe_code = "forbid"`, `bumpalo` 3.20.4, `rayon`
1.12.0) :

| Essai | Résultat |
|-------|----------|
| A. Bibliothèque standard seule : threads de travail **persistants** ; la boucle de chaque worker possède son `Bump` ; chaque tâche (`for<'t> FnOnce(&TaskScratch<'t>)`) reçoit un emprunt de l'arène pour la durée de son exécution ; à la fin de l'étape, la boucle fait `reset()` | **compile et tourne** ; une tâche qui tente de garder une référence de l'arène après son exécution est **refusée** à la compilation (E0521) |
| Prêter à un thread persistant un emprunt de l'arène qui dure toute l'étape (`&mut Bump` envoyé à un thread non borné) | **refusé** (E0597, E0499) : un thread persistant ne peut recevoir qu'une donnée `'static` |
| B. `rayon::scope` : une arène par voie, prêtée `&'scope mut` à **une** tâche de la portée ; ce qu'elle y alloue est passé, en lecture, à d'autres tâches de la même portée, sur d'autres threads | **compile et tourne** ; mais seule la tâche qui tient l'arène peut y allouer |
| Deux tâches d'une portée qui allouent dans la même arène | **refusé** (E0277) : `Bump` n'est pas `Sync` |
| C. `rayon` + arène locale au thread (`thread_local!` + `RefCell`), remise à zéro sur chaque thread par `rayon::broadcast` | **compile et tourne** ; la donnée est bornée à la fermeture qui l'emprunte, donc à la tâche |

Le contrat a donc deux niveaux :

- **(a) Toujours exprimable : une arène de tâche.** La boucle de chaque worker possède son
  `WorkerArena` et la prête à chaque tâche qu'elle exécute (`TaskScratch<'t>`). Une donnée de
  travail vit le temps de la tâche. Quand la boucle passe à une tâche d'une étape nouvelle
  (une lecture atomique du numéro d'étape publié par l'orchestrateur), elle remet son arène à
  zéro, avec accès exclusif. **Coût : aucun verrou, aucune opération atomique par
  allocation**, une lecture atomique par tâche pour le numéro d'étape. C'est la forme A de
  l'essai ; `ordonnanceur.md` la retient : `t3dd_tasks` possède la boucle de ses workers et
  honore ce niveau (son §3.16). (La forme C, arène locale au thread, ne servirait qu'avec une
  bibliothèque qui ne laisse pas posséder la boucle ; elle n'est pas retenue.)
- **(b) Le partage entre tâches d'une même étape : non offert.** L'essai B montre qu'il ne
  serait exprimable que par une **portée** dont une tâche tient l'arène d'une voie ;
  `ordonnanceur.md` ne l'offre pas (son §3.16), c'est un fait. Ce qui le remplace : **une
  donnée qui doit passer d'une tâche à une autre va dans un `FrameBuffer`** possédé par la
  tâche ou le système qui la produit, ou par l'emplacement de frame, à capacité gardée,
  sans allocation en régime établi.

Ce que ce contrat **n'est pas** : « aucun verrou » au sens où une bibliothèque d'arènes
partagées le promettrait. `bumpalo-herd` et la réserve de `bump-scope` prennent un verrou de
la bibliothèque standard à chaque prise d'arène (lu dans leur source le 2026-11-17) : un
verrou non disputé par worker et par étape reste un verrou sur le chemin d'une frame
(`07-conventions-rust.md`) ; elles restent des témoins de mesure (`prep-memoire`, partie B),
pas une solution.

**L'appel interne d'une commande par un système** (`DeferredWriter::send`, `ecs.md` §3.8 ; le
nom `CommandSender` des premières écritures est retiré) : ses arguments vivent
jusqu'à la frontière de commandes, au-delà de la tâche. Ils voyagent dans le
**`DeferredWriter` de `ecs.md`**, avec la même clé d'ordre que les changements différés (rang
du système, rang de bloc, ligne, rang de l'enregistrement) : un seul mécanisme, un seul ordre
déterministe, des tampons à capacité gardée, zéro allocation en régime établi (tour d'accord
final, point 5). Un système ne peut pas envoyer une écriture de réglage : refus nommé
(question 6 de `reglages.md`, tranchée par le mainteneur : le code du jeu ne change pas un
réglage en pleine partie, DEC-108).

Ce qui fait défaut chez Unreal et ce qui le remplace : une pile mémoire dont une donnée
peut survivre à sa marque sans que rien ne le voie (`MEM-F6`, CL-12) ; ici c'est une erreur
de compilation.

### 6.2 Rien ne dépend de « la bonne opération »

Chez Unreal le sort d'un tableau réutilisé dépend de l'opération employée (`MEM-F2`, CL-4).
Ici, les conteneurs de frame et les conteneurs gardés **n'ont qu'une opération pour se
vider**, `recycle`, qui garde la capacité. Aucun seuil de rétrécissement, aucune opération
qui libère par effet de bord. La capacité ne baisse que par `release_capacity`, que seule
l'étape `trim` de son propriétaire appelle (§6.4), avec la politique écrite dans les
réglages.

Une arène garde, après remise à zéro, la taille de son régime : bumpalo garde son dernier
bloc, le plus grand (lu dans `Bump::reset`, version 3.20.4) ; la taille initiale de chaque
arène est un réglage, arrondie au multiple de la page. Après échauffement, une tâche ne
demande donc plus rien au tas global, quelle que soit la taille de ses données (EX-13).

**Le pool est fait de blocs.** Un `Pool<T>` est une table de blocs de taille fixe
(`slots_per_block`, une puissance de deux, au moins `memory.pool.min_slots_per_block`, tirée
de `memory.pool.default_block_bytes` ; l'allocation du bloc s'arrondit à la page,
amendement 8 point 4). La table des blocs ne contient que des pointeurs : elle est réservée pour
`initial_blocks` à la création et double quand elle est pleine — une copie de pointeurs, les
objets ne bougent jamais. Un handle donne le bloc par décalage et l'emplacement par masque.
Le nombre maximal de blocs vient du réglage `memory.pool.max_bytes` (à clé par pool), dont le
défaut est une règle : le budget mémoire du processus (`memory.budget_bytes`) ; aucun pool n'a
donc de plafond en dur. `initial_blocks` vient du propriétaire : la capacité qu'il sait
nécessaire au chargement (le nombre d'objets d'une scène, par exemple), au moins un bloc ; ce
n'est pas une valeur de comportement, c'est une donnée de son contenu.

| Forme | Grandir | Rendre au système | Lire |
|-------|---------|-------------------|------|
| à plat (`Vec` unique ; **choix par pool**, `Refuse` seulement, depuis Q-C2) | réallouer et **déplacer tous les objets** : un pic au milieu d'une frame (D15), d'où la capacité fixée à la création | impossible par morceau | un accès |
| **par blocs (retenue)** | **une allocation d'un bloc**, aucun déplacement | un bloc entièrement libre se rend ; les générations de ses emplacements sont gardées à part (4 octets par emplacement), pour qu'aucun handle périmé ne redevienne valide | un accès de plus (la table des blocs, petite, reste dans le cache) |

Les deux politiques, une fois le pool plein :

| Politique | Pool plein, sous `max_blocks` | Pool plein, à `max_blocks` |
|-----------|-------------------------------|-----------------------------|
| `Refuse` (capacité fixée au chargement) | `PoolFull` : le pool ne grandit **jamais** après sa création ; sa capacité est `initial_blocks` | `PoolFull` |
| `GrowAndReport` | **une allocation d'un bloc** (`slots_per_block × taille de T`, arrondie à la page), et, quand la table de pointeurs est pleine, sa copie au double ; comptées par C-2 et donc visibles ; un avertissement au journal ; une croissance comptée dans `memory.pool.list` | `PoolFull`, et une erreur au journal (`memory.pool_full`) qui nomme le pool et son plafond |

Le défaut est un réglage par module (`memory.pool.default_overflow`).

**Ce que la mesure a tranché** (`prep-memoire` partie C, §12 « Résultats de `prep-memoire` » ;
machine chargée ; éléments de 16, 64 et 256 octets, pools de 1 024, 65 536 et 1 048 576
emplacements).

- **Q-C2, blocs ou à plat.** Les blocs coûtent à la lecture quand le pool tient dans le cache :
  à 1 024 emplacements, une lecture par handle valide prend 33 à 41 % de plus que la forme à
  plat (1,21 contre 0,86 ns à 16 octets ; 2,01 contre 1,51 ns à 256), et le parcours 12 à 65 %
  de plus, hors du bruit ; au-delà du cache (65 536 et 1 048 576), la lecture est dans le
  bruit, et le parcours aussi sauf trois cas hors du bruit : 55 % plus lent à 16 octets et
  1 048 576 emplacements, 7 et 5 % à 65 536 emplacements (16 et 64 octets, sous 10 %). En
  échange, **la pire insertion qui fait grandir** reste de l'ordre de la dizaine de
  microsecondes par blocs (9,5 à 11,0 µs pour 1 048 576 emplacements, selon la taille des
  objets) quand la forme à plat déplace tout : **0,44 ms, 1,12 ms et 3,24 ms** (16, 64 et 256
  octets ; à 64 octets l'écart est dans le bruit, la forme à plat dispersant de 1,6 ms).
  Chaque forme gagne donc sur un point au-delà du bruit : **on combine** (DEC-130, qui remplace
  le seuil de 10 % de la première règle et donne le même résultat). Les blocs restent la forme
  par défaut (seuls à grandir sans pic, D15, et à rendre un bloc), et
  **la forme à plat devient un choix par pool** (`PoolLayout::Flat`, réglage
  `memory.pool.layout`, §9), seulement avec `Refuse` et une capacité réservée au chargement :
  aucune croissance possible pendant le jeu. Elle sert un pool petit et chaud dont le
  propriétaire connaît la taille. **Une forme à plat demandée avec `GrowAndReport`** (le défaut
  de `memory.pool.default_overflow`) n'est jamais corrigée en silence (REG-14) : `Pool::new`
  la refuse avec le code `memory.pool_layout_needs_refuse`, qui nomme le pool, les deux
  réglages et la valeur à poser (`refuse`), et l'écriture de `memory.pool.layout = flat` pour un
  pool dont le débordement effectif est `grow_and_report` est refusée par le registre avec le
  même message (combinaison invalide détectée et expliquée, REG-6). Une seule taille de bloc a été mesurée (64 Kio) : le facteur
  de `memory.pool.default_block_bytes` reste à mesurer.
- **Q-C1, chez nous ou `slotmap`.** Face à `SlotMap`, le témoin à plat écrit en Rust sûr lit
  aussi vite partout, sauf sur trois cas où il est **33 à 34 % plus lent**, hors du bruit (64 et
  256 octets à 1 048 576 emplacements : 14,85 contre 11,06 ns et 15,88 contre 11,95 ns ; 256
  octets à 1 024 : 1,51 contre 1,12 ns, un petit pool). Par un **handle périmé** dont
  l'emplacement a resservi, `SlotMap` répond plus vite, hors du bruit, dans 8 cas sur 9, de 1,2
  à 2,1 fois (64 octets à 65 536 emplacements : 0,73 contre 1,49 ns ; 256 octets à 1 048 576 :
  4,75 contre 8,15 ns) ; par un handle périmé sur un emplacement libre, le témoin est plus
  rapide à 1 024 emplacements et dans le bruit ailleurs. Le témoin **parcourt 1,2 à 7,7 fois
  plus vite** partout. Face à `DenseSlotMap`, il lit aussi vite par un handle valide (plus vite
  à 16 octets et 1 048 576), moins vite par un handle périmé, parcourt jusqu'à 3,7 fois moins
  vite, et `DenseSlotMap` retire 2 à 9 fois moins vite. **Tranché par
  le mainteneur** (question 12, DEC-129, lu avec DEC-130) : chaque option gagne sur un point,
  donc on garde la plus rapide là où elle l'est et on reprend l'idée de l'autre. **Les deux
  formes du pool sont écrites chez nous en Rust sûr** ; `slotmap` n'est pas une dépendance du
  moteur. Les retards lisibles de notre forme se corrigent au lot L3, en reprenant au besoin
  l'idée de `slotmap` : sa génération dit aussi si l'emplacement est pris (impaire : pris ;
  lu dans `src/basic.rs` de `slotmap` 1.1.1, `Slot::occupied`), si bien qu'une lecture, valide
  ou périmée, ne compare qu'un mot. Ce qu'on ne reprend pas : le recouvrement de la valeur et
  du lien vers l'emplacement libre suivant par une `union`, impossible sans `unsafe`. Aucune
  ligne de son code n'est reprise ; c'est une piste, que `bench/pool` jugera. Puis ce banc (L9) compare notre pool à `SlotMap` et à `DenseSlotMap`, opération par
  opération (celles de la partie C de `prep-memoire`) : **aucune opération ne doit rester plus
  lente que `slotmap` au-delà du bruit** ; s'il en reste une, elle se corrige encore, par
  amendement si la forme doit changer. Notre avance au parcours (1,2 à 7,7 fois) ne doit pas
  être perdue en route : le même banc la suit.

### 6.3 La machine : ce qui se lit, ce qui se fixe à la compilation (DEC-105)

Le moteur ne suppose jamais la machine sur laquelle il tourne (DEC-105). Ce socle lit ce qu'il
peut, **une seule fois**, et le passe à ceux qui en ont besoin ; il ne garde en constante que
ce qui ne peut pas être autrement, et le vérifie.

| Grandeur | Comment le moteur la connaît | Exemple : la machine de mesure (M2 Max, relu le 2026-11-17) | Ce qu'elle change |
|----------|------------------------------|----------------------------------------------------------------|-------------------|
| taille de page | **lue au démarrage** par `t3dd_alloc` (voies de lecture par système : tableau ci-dessous) | 16 Kio | toute taille de bloc d'arène et de pool est un multiple de la page lue, jamais de 4 Kio supposés ; la plus petite arène coûte une page dès son premier octet (CL-2) |
| ligne de cache | **lue au démarrage** par `t3dd_alloc` (tableau ci-dessous) | 128 octets | l'alignement de `CacheAligned<T>` est une **constante de compilation par cible**, parce qu'un alignement de type ne peut pas varier à l'exécution : 128 octets sur `aarch64` et `x86_64` (sur x86, deux lignes de 64 se chargent par paire). Au démarrage, si la ligne lue dépasse la constante, le moteur le journalise (avertissement nommé, code `memory.cache_line_larger`) et `memory.status` le dit : le moteur reste correct, seul le faux partage peut revenir. Sur une cible absente du tableau des constantes, la valeur prise est la plus grande connue (128) : un alignement trop grand coûte de la place, jamais de justesse |
| les deux, pour l'ordonnanceur | **une seule lecture**, par `t3dd_alloc`, passée à `read_topology(line_bytes, page_bytes)` (`ordonnanceur.md` §3.3) | — | aucune crate ne relit ces clés de son côté |
| **mémoire** | deux faits (accord avec `reglages.md` `0ccf7b2`, §3.6) : `memory.total_bytes`, la mémoire physique, lue une fois ; **`memory.allowed_bytes`**, la mémoire que **le processus** a le droit d'utiliser : la plus petite de la mémoire physique et de la limite posée au processus (groupe de contrôle sous Linux ; objet de tâche sous Windows : non lisible sans `unsafe` en P1, ci-dessous ; sous macOS, aucune limite par processus exposée, donc la mémoire physique). `memory.allowed_bytes` est lue au démarrage avec les autres, puis **relue à l'intervalle de la pression**, dans la même tâche de service (§6.4) : une limite de conteneur peut changer en marche | 96 Gio, permise = physique | **toute règle « par Gio » lit `memory.allowed_bytes`, jamais la mémoire physique** : le budget des anneaux du journal (§3.5), le plafond des pools (§6.2), les seuils de pression dérivés (§6.4), le journal de structure de `ecs.md`. Quand elle change en marche, la façade pousse le fait au registre (`setting.fact.changed`), les règles se réévaluent, et chaque propriétaire applique la nouvelle valeur à ce qu'il crée ensuite (un nouvel anneau, un nouveau bloc) ; rien d'existant n'est coupé : le vidage des caches (§6.4) est la seule réponse à une baisse |
| niveaux de cœurs, nombre de cœurs, caches par niveau | lus par `t3dd_topology` (`ordonnanceur.md`), pour **un, deux, trois niveaux ou plus**, et pour les seuls cœurs que le processus a le droit d'utiliser ; relus quand le matériel disponible change | deux niveaux (8 + 4), L2 de 16 Mio par groupe de 4 cœurs performance, aucun cache de niveau 3 annoncé | les arènes sont **une par worker**, quel que soit leur nombre ; un worker ajouté en marche reçoit la sienne à sa création, un worker retiré rend la sienne à sa fin (étiquette `memory.arenas`) |
| grandes pages | aucune pour un programme sur Apple Silicon : les demandes de pages de 2 Mio y échouent (forum des développeurs Apple, https://developer.apple.com/forums/thread/713579, lu le 2026-11-17) | aucune | T-CPU-7 : « spécifiée seulement » ici ; sur Linux et Windows, mimalloc sait les demander, le design qui les visera (P4) le mesurera ; depuis la seconde passe, un réglage éteint par défaut, ses chemins par système et ses tests de CI : §6.7 (DEC-154) |

**Les voies de lecture, par grandeur et par système** (DEC-083 : rien ici ne demande `unsafe` ;
recherche du 2026-11-17, bibliothèques et licences en §10). macOS est mesuré sur la machine de
référence ; **Linux et Windows sont conçus, non mesurés** : la CI compile et exécute ces
lectures, aucun chiffre n'en sort (DEC-105, point 4). **Amendement 2 (DEC-148)** : la première
colonne vaut pour **tous les systèmes d'Apple que `sysctl` porte** (macOS, iOS et iPadOS, tvOS,
visionOS : README et `src/lib.rs` de `sysctl` 0.7.1, lus le 2026-11-19 ; le noyau est le même), la
deuxième pour **Linux et Android** (même noyau : `page_size` lit la page par l'interface POSIX
sur tout Unix, `src/lib.rs` de `page_size` 0.6.0 ; `sysinfo` 0.40.4 nomme Android parmi ses
systèmes et le lit par son code Linux, README et `src/unix/mod.rs`, lus le 2026-11-19). Les
lectures d'iOS, d'iPadOS et d'Android sont **conçues, non mesurées** ; la CI les compile (étape
`mobile-targets`, `workspace.md` §15.17). Deux points restent `[à vérifier sur un appareil]` :
la clé de pression de la première colonne, lisible ou non par une application d'iOS dans son bac
à sable, et le fichier de pression du noyau, lisible ou non par une application d'Android.
Illisible sous Android, la règle de la mémoire disponible (`sysinfo`) prend le relais, comme sous
Linux sans ce fichier ; illisible sous iOS, la pression reste lue comme normale, le fait est
marqué absent avec sa raison, et `memory.status` le dit.

| Grandeur | macOS, iOS, iPadOS (`sysctl`) | Linux, Android | Windows |
|----------|-------|-------|---------|
| page | `sysctl` 0.7.1 : `hw.pagesize` | `page_size` 0.6.0 (interface sûre) | `page_size` 0.6.0 |
| ligne de cache | `sysctl` : `hw.cachelinesize` | fichier du noyau `/sys/devices/system/cpu/cpu0/cache/index0/coherency_line_size`, lu par `std::fs` ; à défaut, sur x86-64, `raw-cpuid` 11.6.0 (taille de ligne de l'instruction d'identification) | x86-64 : `raw-cpuid` 11.6.0 ; **aarch64 : non lue** (aucune interface sûre trouvée), constante de la cible (128) et `memory.status` le dit |
| mémoire physique | `sysctl` : `hw.memsize` | `sysinfo` 0.40.4, option `system` : `System::total_memory` | `sysinfo` : `System::total_memory` |
| mémoire permise | = physique (aucune limite par processus exposée) | `sysinfo` : `Process::cgroup_limits` du processus (groupes de contrôle v1 et v2, la plus petite limite en remontant la hiérarchie, lu dans sa source le 2026-11-17 ; https://docs.kernel.org/admin-guide/cgroup-v2.html), puis le plus petit avec la physique | **= physique en P1**, et `memory.status` le dit : la limite d'un objet de tâche ne se lit que par `QueryInformationJobObject`, `unsafe` dans `windows` et `windows-sys` ; `win32job` 2.1.0 (MIT OR Apache-2.0, interface sûre) ne sait que **créer** un objet de tâche, pas lire celui qui contient le processus (lu dans sa source, `src/job.rs`) ; `sysinfo` ne le lit pas. Le premier design qui ouvrira une crate-frontière des appels de Windows y ajoutera cette lecture, après sa propre recherche (DEC-083) |
| pression | `sysctl` : `kern.memorystatus_vm_pressure_level` (§6.4) | pression du noyau (PSI) lue par `std::fs` : le fichier `memory.pressure` du groupe de contrôle du processus s'il existe, sinon `/proc/pressure/memory` (https://docs.kernel.org/accounting/psi.html) ; sans PSI, la règle de la mémoire disponible, comme sous Windows | mémoire disponible (`sysinfo` : `System::available_memory`) comparée à deux seuils dérivés de la mémoire permise (§6.4, §9) |

Si une lecture échoue, la valeur prise est la plus prudente (page 4 Kio pour les arrondis,
ligne 128, mémoire permise = physique), `MachineMemoryFacts::how_read` le note et un
avertissement le dit.

**Ce que les règles de ce socle donnent sur d'autres machines** (DEC-105, point 2) :

| Machine | Ce qui change |
|---------|---------------|
| très petite : 1 à 2 cœurs, un seul niveau, pages de 4 Kio, 2 à 4 Gio | une ou deux arènes de tâche, de 4 pages (16 Kio) au départ ; blocs de pool de 4 pages ; anneaux du journal créés seulement pour les threads qui écrivent, bornés par le budget du journal (§3.5) : moins de 1 Mio en tout ; aucune lecture de niveau supposée |
| très grosse : 128 à 256 threads, plusieurs niveaux, 512 Gio | une arène par worker, créée avec lui ; pas de plafond fixe du nombre d'écrivains du journal (§3.5) ; budget des anneaux borné par la mémoire permise (256 Mio) ; l'alignement reste 128 |
| conteneur étroit : hôte de 64 cœurs et 256 Gio, processus limité à 512 Mio | `memory.allowed_bytes` = 512 Mio : budget des anneaux 1 Mio (le plancher, 0,1 % donnant 0,5 Mio) ; plafond d'un pool 512 Mio ; seuils de pression dérivés de 512 Mio (§6.4), et sous Linux la pression lue est celle du groupe de contrôle, pas celle de l'hôte. Si l'orchestrateur porte la limite à 2 Gio en marche, la relecture suivante le voit : le budget passe à 2 Mio pour les anneaux créés ensuite |
| cible inconnue du tableau des constantes | alignement 128 (le plus grand connu), page et ligne lues ; si la lecture échoue, valeurs les plus prudentes (page 4 Kio pour les arrondis, ligne 128) et un avertissement |

Ce qui ne se mesure que sur la machine de mesure (le coût des arènes, du journal, des
pools, des lectures) est **conçu** pour les autres et le dit.

### 6.4 Vider les caches du moteur, sur commande et sur pression

Ce qui se gagne sur Unreal n'est pas un retour plus précoce des blocs libres (chez lui aussi
un bloc entièrement libre et une grande allocation repartent au système tout de suite) ;
c'est le vidage de ce que le moteur garde, piloté et lu par commande, et déclenché par la
pression du système, qu'Unreal ne lit que pour l'afficher (`MEM-F14`).

**Le mot « trim ».** `memory.trim`, `TrimScope`, `RunningModule::trim` et `memory.trimmed`
emploient un terme générique du métier, pas un nom d'Unreal : la bibliothèque C de GNU rend la
mémoire libre du tas au système par `malloc_trim`
(https://man7.org/linux/man-pages/man3/malloc_trim.3.html), et Android demande aux applications
de rendre leurs caches par `onTrimMemory`
(https://developer.android.com/reference/android/content/ComponentCallbacks2, lus le
2026-11-17). La spec l'emploie, entre guillemets, pour décrire ce que fait Unreal ; le mot
est plus ancien et plus large que lui. Nos types disent ce qu'ils font (portée, rapport) et ne reprennent aucune forme d'Unreal (ni époque diffusée aux
threads, ni message aux abonnés).

- **Par où le vidage atteint un conteneur, sans verrou ni `Arc`.** Un conteneur qui garde de
  la capacité appartient à un module, au monde de l'ECS ou à un worker ; il n'est ni
  `'static` ni partagé. Le vidage passe donc **par son propriétaire, avec son accès
  exclusif** :
  - un **module** (ou une partie du socle : ECS, frame, scène) reçoit l'étape `trim` de son
    cycle de vie (`RunningModule::trim(&mut self, …)`, §3.7) au nœud exclusif S5 du lot de
    service, au point de service de la frontière de frame ; la façade possède chaque
    `RunningModule` et le prête au lot, qui l'appelle par `&mut`. Le module rend ce qu'il garde : blocs libres de ses pools
    (`release_free_blocks`), capacité de ses `RetainedVec` au-delà de leur longueur ou de
    leur plus haut niveau récent (`release_capacity`), ses caches propres ;
  - les **arènes** appartiennent à la boucle de leur worker : la façade incrémente un
    numéro de demande (`trim_requested_epoch`, une valeur atomique) ; chaque worker le lit
    une fois par étape, à sa remise à zéro, et ramène alors son arène à son plus haut niveau
    récent (`WorkerArena::end_stage`) ;
  - les **`FrameBuffer`** des emplacements de frame appartiennent à `frame.md`, qui les
    traite à son étape `trim`.
  Ce qui est ainsi libéré retourne à l'allocateur global. **Qu'il le rende au système n'est
  pas acquis** : mesuré (`prep-memoire` A5, §12), mimalloc 3 n'a rendu **rien** d'un Gio
  libéré, ni à son délai de purge (1 s par défaut, `options.c` de la version embarquée), ni
  5 s après, que le processus dorme ou qu'il alloue toutes les millisecondes (20 processus sur
  20). Le source de la version embarquée le dit : une purge n'est tentée qu'à la libération
  d'une page entière, une fois le délai passé (`_mi_arenas_collect`, appelé seulement depuis
  `page.c` et `theap.c`) ; un programme qui ne libère plus de page ne rend rien. Que faire :
  question 11 du §13. Les
  `trim` des modules passent dans le nœud exclusif de S5, module après module (§3.7) ; ce
  qu'un module garde **dans le monde** est vidé côté monde : les magasins dans les nœuds parallèles
  de S5, un par magasin (`trim_nodes(world)`, `ecs.md`), le reste par `World::trim` au début du
  nœud exclusif de S5.
- **Qui le déclenche.** La commande `memory.trim` (portée : arènes, pools, tampons,
  tout) ; la pression du système quand elle atteint le niveau réglé ; jamais une opération
  de conteneur. Le vidage se fait au nœud S5 du lot de service qui suit, au point de service de
  la frontière de frame, jamais au milieu d'une frame. Chaque propriétaire écrit ce qu'il a rendu dans le `TrimReport`, que
  la commande renvoie et que l'événement `memory.trimmed` porte.
- **La pression.** Sur macOS, une tâche de service lit `kern.memorystatus_vm_pressure_level`
  (lu sur la machine le 2026-11-17 : 1, normal ; niveaux de la source du noyau :
  https://cs.iossec.tech/xnu/latest/source/doc/vm/memorystatus_notify.md) et publie le
  niveau dans une valeur atomique ; un changement émet `memory.pressure.changed`, et le
  conducteur lit la valeur à chaque point de service pour déclencher le vidage. Chromium et
  Firefox lisent la même clé, en plus d'une source d'événements du système (leur observateur
  de mémoire pour macOS, dans `xpcom/base` sur https://searchfox.org/firefox-main/, lu le
  2026-11-17).
- **La pression sous Linux et Windows** (conçus, non mesurés ; voies de lecture : §6.3).
  Sous Linux, la pression du noyau (PSI) donne la part du temps où des tâches attendent la
  mémoire : `warning` quand la part « some » sur 10 s atteint
  `memory.pressure.psi_warning_percent` (7 %), `critical` quand la part « full » atteint
  `memory.pressure.psi_critical_percent` (70 %). Ces deux défauts sont ceux du démon qui libère
  la mémoire sous Android, ramenés à une seconde : 70 ms de blocage partiel et 700 ms de
  blocage complet par fenêtre d'une seconde
  (https://android.googlesource.com/platform/system/memory/lmkd/+/ffce101/README.md, lu le
  2026-11-17). Sous Windows, et sous Linux sans PSI, la mémoire disponible est comparée à deux
  seuils : `memory.pressure.available_warning_bytes` et `…_critical_bytes`, des règles qui
  lisent `memory.allowed_bytes` (§9). C'est la méthode de Chromium sous Windows, qui n'a pas de
  signal du système et interroge une fois par seconde (en-tête de son observateur de la pression mémoire
  sous Windows, dans sa bibliothèque de base, révision `8733d815f`, site des sources de
  Chromium, chromium.googlesource.com, lu le 2026-11-17) ; ses seuils pour une grosse machine, 1 000 et 400 Mo de mémoire libre,
  relevés dans une révision ancienne de sa source, sont `[à vérifier]`. La notification de
  ressource mémoire de Windows (`CreateMemoryResourceNotification`) n'est appelable que par
  `unsafe` : non retenue (DEC-083).
- **Être prévenu au lieu d'interroger** (recherche du 2026-11-17, DEC-083) :

  | Piste | Ce qu'elle donne | Pourquoi elle n'est pas retenue en P1 |
  |-------|------------------|----------------------------------------|
  | filtre mémoire de `kqueue` (`EVFILT_VM`, `NOTE_VM_PRESSURE`), par `nix` 0.31.4 (MIT), interface sûre | un thread bloqué sans réveil jusqu'à l'événement | **essayé** dans un projet d'essai (`unsafe_code = "forbid"`) : l'inscription est **refusée** par le noyau pour un programme ordinaire (`EV_ERROR`, code 45, « non pris en charge ») ; le noyau ne l'accepte qu'avec ce filtre précis, réservé (source du noyau : https://git.saurik.com/apple/xnu.git/blob/7ee9d059c4eecf68ae4f8b0fb99ae2471eda79af:/bsd/kern/vm_pressure.c) |
  | source d'événements de la file du système (`DISPATCH_SOURCE_TYPE_MEMORYPRESSURE`), voie documentée par Apple, par `dispatch2` 0.3.1 | aucun réveil jusqu'à l'événement ; le gestionnaire tourne sur un thread du système | `DispatchSource::new` est `unsafe` à appeler dans `dispatch2` 0.3.1 (https://docs.rs/dispatch2/0.3.1/dispatch2/struct.DispatchSource.html#method.new ; lu aussi dans sa source, `src/generated/mod.rs`, le 2026-11-17) : il faudrait une crate-frontière ; le gestionnaire tourne hors de l'ordonnanceur (il ne ferait que poser la valeur atomique et réveiller le conducteur) |
  | lecture de la clé, par `sysctl` (retenue) | une lecture par intervalle | — |

  **Retenue : la lecture, avec un intervalle qui s'allonge au repos.** Tant que des lots
  tournent, la valeur est lue à l'intervalle `memory.pressure.poll_interval_ms` (1 s) par
  la tâche de service ; quand tout dort, l'intervalle est multiplié par
  `memory.pressure.idle_backoff_factor` (2) à chaque lecture sans changement, jusqu'à
  `memory.pressure.idle_poll_max_ms` (10 s), et revient à 1 s dès que le moteur se réveille
  ou que le niveau change. La même lecture relit `memory.allowed_bytes` (§6.3). Au repos, cela fait **0,1 réveil par
  seconde**. La source d'événements du système ferait 0 : c'est une crate-frontière que ce
  design ne demande pas (on peut faire autrement, DEC-083). Le mainteneur a retenu la
  lecture, sans aucun `unsafe` (DEC-108, question 8 du §13).
- **Une pression simulée : un seul moyen** (accord avec `reglages.md` §3.6). `t3dd_alloc`
  garde **une** valeur de remplacement (`simulate_pressure`). `memory.pressure.simulate
  {level}` est un **alias** de `setting.fact.simulate {facts: {"memory.pressure": level}}` :
  les deux arrivent à cette valeur, puis suivent le chemin ordinaire — `pressure()` rend le
  niveau simulé, `memory.pressure.changed` est émis, le conducteur déclenche le vidage, la
  façade pousse le fait au registre et les réglages qui le lisent se réévaluent.
  `setting.fact.clear` rend la lecture réelle. Comme tout fait simulé, en développement
  seulement.
- **Réveils par seconde au repos, venus de ce socle** : journal **0** (réveil par l'écrivain,
  §3.5) ; pression **0,1** (intervalle allongé) ; rien d'autre. La seconde passe en faisait
  environ 11.
- **Ce qui se lit, et ce qui ne se lit pas.** `memory.status` rend ce que le moteur sait lire
  sans crate-frontière :
  - la **mémoire résidente** du processus (`memory-stats`, qui lit `resident_size`) ;
  - le **rapport de l'allocateur global** (`MiMalloc::stats_json`, option `extended`,
    version 3 : interface sûre, qui alloue, donc seulement dans une commande). **Relevé**
    (`prep-memoire` A5, build sans statistiques détaillées de mimalloc) : il remplit la
    mémoire réservée et engagée, les purges (appels et octets), les appels au système, les
    pages et les arènes, les threads et les tas, et un bloc `process` (résident, engagé, temps
    écoulé, temps utilisateur et système, défauts de page) ; il laisse à zéro ce qui demande
    les statistiques détaillées (`malloc_requested`, `malloc_normal`, les classes de taille
    `malloc_bins`). Son compteur `purged` dit ce que mimalloc a demandé au système, pas ce
    que l'empreinte a perdu : à la fin des processus de A5, il comptait 255 purges et
    1 017 Mio alors que l'empreinte relevée à 5 s n'avait pas bougé, et le même rapport, lu
    à 5 108 ms, gardait 1 033 Mio engagés (`committed`) et 1 083 Mo engagés au processus
    (`process.commit_current`) : **non expliqué** ;
  - les totaux **par étiquette**, les arènes, les pools ;
  - l'**empreinte** (la grandeur du Moniteur d'activité) : **non disponible**, et la
    réponse le dit avec sa raison. La lire demande `task_info` du noyau (un appel C, donc une
    crate-frontière) ou `libproc`, écartée pour son coût de build (§10). Elle diffère du
    résident quand la mémoire est rendue en « réutilisable » (CL-3). Ce qui lèverait la
    limite : la crate-frontière des appels au système de macOS, si `ordonnanceur.md` en
    demande une (la lecture s'y ajouterait par amendement), ou une bibliothèque sûre sans
    `bindgen`. **Ce que l'écart pèse, mesuré** (`prep-memoire` A5) : tout ce qui est rendu.
    Une mémoire rendue en « réutilisable » quitte l'empreinte et reste résidente : snmalloc a
    rendu 1 020 Mio d'empreinte et 0 Mio de résident. Le résident ne montre donc jamais ce
    que l'allocateur rend sous macOS. Le test du vidage (§12) lit l'empreinte par la commande
    du système `/usr/bin/footprint`, comme le banc, sans `unsafe` ; `memory.status`, lui, la
    dit non disponible jusqu'à ce que le complément 2 ait tranché la voie du retour
    (question 11, DEC-129).
  Ce qu'aucune étiquette ne couvre s'écrit « non étiqueté » (résident moins étiqueté).
- **Forcer l'allocateur global** à rendre tout de suite. La règle de Q-A3 voulait 90 % rendus
  dans le délai de purge ; mimalloc 3 en a rendu **0 %** à 1 s comme à 1,5 s (§12) : la
  question est remontée au mainteneur (question 11 du §13), qui a répondu (a) (DEC-129) : **les
  deux voies sans `unsafe` ni dépendance nouvelle se mesurent d'abord** (complément 2 de la
  demande, Q-A3 bis), et la première qui rend au moins 90 % en 1,5 s sans ralentir le reste
  est prise ; si aucune ne le fait, la question revient avec les chiffres. **Recherche faite** (DEC-083,
  2026-11-18 ; sources de la version embarquée lues dans le registre local, `libmimalloc-sys`
  0.1.49 et `mimalloc` 0.1.52). Quatre voies, de la plus sûre à la moins sûre :

  | Voie | Ce qu'elle fait | Sans `unsafe` chez nous ? | Ce qui manque pour la prendre |
  |------|-----------------|:---:|-------------------------------|
  | **délai de purge à zéro** (`purge_delay = 0`, option documentée de mimalloc : https://microsoft.github.io/mimalloc/environment.html) | mimalloc purge à chaque libération d'une page au lieu d'attendre (« purge directly », `mi_arena_schedule_purge` dans `arena.c`) | **oui**, si la variable `MIMALLOC_PURGE_DELAY=0` est posée **avant** le lancement du processus : mimalloc lit ses options au chargement (`_mi_options_init`, appelé par `init.c`) ; le moteur ne peut pas la poser lui-même (`std::env::set_var` est `unsafe` en édition 2024, et arriverait trop tard) ; pas de défaut changeable à la compilation (dans `options.c`, la valeur 1 000 est écrite telle quelle, sans macro `MI_DEFAULT_…`, et le script de build de `libmimalloc-sys` ne transmet pas de définition) ; `mi_option_set` existe, mais seulement dans un bloc `extern "C"` de `libmimalloc-sys` (`src/extended.rs`), donc `unsafe`, et la crate `mimalloc` ne l'offre pas. Qui la pose : l'outil `t3dd` qui lance le jeu et l'éditeur ; dans un jeu livré pour macOS, la clé `LSEnvironment` de l'`Info.plist` (documentation d'Apple archivée : seulement pour une application lancée par les services de lancement, https://developer.apple.com/library/watchos/documentation/General/Reference/InfoPlistKeyReference/Articles/LaunchServicesKeys.html ; `[à vérifier]` sur macOS 27) ; à défaut, le programme se relance lui-même avec la variable (`std::process::Command::env`, sûr ; un lancement de plus, 2,65 ms mesurés par A6) | son **coût** : rendre à chaque page libérée est ce que snmalloc paie sur A3 (2,3 à 2,8 fois plus lent sur un tampon de 64 Mio) ; probable pour mimalloc, **non mesuré** ; et elle vaut tout le temps, pas seulement au moment choisi |
  | **coup de pouce** | le service mémoire prend puis rend un grand bloc une fois le délai passé, pour qu'une page se libère et que la purge parte | **oui**, sans dépendance | repose sur un fonctionnement interne de mimalloc (§6.4 plus haut), qu'une version suivante peut changer ; **non mesuré** |
  | **`mi_collect(true)` par une crate-frontière à nous** | demande à mimalloc de tout rendre, au moment choisi ; la voie que donnent sa documentation et son mainteneur (https://github.com/microsoft/mimalloc/issues/351) | non : un appel C, sans argument pointeur ni précondition, dans une crate-frontière d'une ligne | n'est admise (DEC-083) que si les deux voies sûres échouent à la mesure ; ce que l'appel rend sous macOS n'est **pas mesuré** |
  | **`brk_alloc`** 0.13.0 (`collect()`, une fonction sûre qui appelle `mi_collect(true)` ; https://docs.rs/brk_alloc/latest/src/brk_alloc/lib.rs.html) | la même chose, l'`unsafe` restant dans la bibliothèque | oui | **à vérifier** : licence lue sur docs.rs seulement (MIT), chaîne et options de `mimalloc` qu'elle active non contrôlées, absente du registre local, `cargo deny` non passé ; publiée le 2026-10-30, petite, peu employée, liée à un autre projet : la règle 07 veut une bibliothèque éprouvée, elle ne l'est pas |

  **En attendant la mesure, rien n'est forcé** : aucune dépendance ni crate-frontière de
  plus, et la limite est dite par `memory.status`. Ce que chaque voie demande à la surface
  de commande et aux réglages est déclaré dès maintenant (§9) : la portée
  `allocator` de `memory.trim`, `memory.release.on`, `memory.allocator.purge_delay_ms`,
  `memory.release.nudge_bytes` et `memory.release.nudge_delay_ms`. **À trancher par la mesure**
  (point C-M4 du §13, DEC-223) : L3 écrit les deux voies sûres derrière ces réglages, aux défauts
  qui ne forcent rien (`memory.release.on = never`, délai de purge de 1 000 ms) ; le complément 2
  de `prep-memoire` dira laquelle prendre, et la prendre sera un changement de valeur.

### 6.5 Des compteurs par étiquette, livrés, sans coût sur le chemin chaud

- Un module déclare ses étiquettes à l'étape `declare` (`ecs.tables`, `render.frame`…) ;
  chacune a un `MemoryAccount` sur 16 bits.
- Les compteurs ne bougent que sur un **événement de bloc** : une arène prend ou rend un
  bloc, un pool grandit ou rend un bloc, un `FrameBuffer` ou un `RetainedVec` change de
  capacité. Une allocation dans une arène, une insertion dans un pool qui a la place, un
  `push` sous le plus haut niveau ne touchent à aucun compteur. En régime établi, le chemin
  chaud n'a donc **aucune** opération de comptage : c'est ce que le test du §12 vérifie.
- L'occupation d'une arène pendant une étape se relève une fois, à sa remise à zéro (une
  lecture), pour tenir son plus haut niveau.
- Les compteurs existent dans tous les builds, livré compris (EX-7). Le tas global non
  étiqueté se lit par différence avec le résident.

Ce que ce suivi ne fait pas, et pourquoi : il ne compte pas chaque allocation du tas global
par étiquette. Il le faudrait pour attribuer une allocation isolée ; ce serait une
enveloppe de l'allocateur global (un `unsafe` à nous) et un coût sur chaque allocation,
exactement le défaut relevé chez Unreal (`MEM-F5`). Comme le chemin chaud n'alloue rien,
l'attribution par bloc suffit (§11).

### 6.6 Budget

| Chemin | Allocations du tas global par frame, régime établi | Opérations sur les compteurs par frame |
|--------|:---:|:---:|
| systèmes chauds, données de tâche, écriture du journal, pools dans leur capacité | 0 | 0 |
| service : pression et mémoire permise | aucune dans le graphe de frame ; la lecture par `sysctl` (et, sous Linux et Windows, par `sysinfo` ou `std::fs`) alloue, une fois par intervalle, sur le thread de service. **Mesuré sur macOS** (`prep-memoire` Q-D2, §12) : 4 allocations et 1 réallocation par lecture, 29 à 37 octets selon le compteur, pour 1,66 µs | 0 |
| service : vidage du journal | 0 (historique borné, alloué au démarrage) | 0 |
| commande `memory.trim` | hors frame, au point de service | quelques-unes par bloc rendu |

Quand rien ne change, ce socle ne fait rien : une arène inutilisée ne coûte qu'une
comparaison à la fin de l'étape, aucun compteur ne bouge, un journal vide ne coûte qu'une
lecture atomique par anneau à chaque point de service, et au repos ce socle ne réveille le
processus que 0,1 fois par seconde (la lecture de la pression, §6.4) (D16).

### 6.7 Seconde passe : allocateur par cible, gros blocs directs, pré-chauffage, grandes pages (DEC-153, DEC-154)

L'étude `docs/references/etude-p1-socle-memoire.md` (§2, §4, recommandations 1 à 4 et 10) et les
décisions DEC-153 et DEC-154 ajoutent quatre choses à la mémoire. Aucune ne touche le chemin chaud ;
chacune a sa mesure.

**L'allocateur se choisit par cible (DEC-153, T-CPU-3 amendé).** Sur les téléphones et les
tablettes qui ont le marquage matériel de la mémoire (Pixel 8 et suivants, iPhone 17 d'après
l'étude, §2.1), l'allocateur du système s'en sert, et un allocateur de remplacement le contourne :
le mainteneur choisit la protection. Le réglage `memory.allocator` (`auto`, `mimalloc`, `mimalloc_v2`, `system` ;
portée projet et plateforme ; prise d'effet `build`) vaut `auto` : **l'allocateur du système sous
iOS, iPadOS et Android, mimalloc ailleurs**. `install_engine_allocator!` reste la seule ligne qui
installe un allocateur ; elle **reçoit le choix** en argument (`install_engine_allocator!(auto)`,
`(mimalloc)`, `(mimalloc_v2)` ou `(system)`), et `auto` se déplie en un choix par `cfg(target_os)` ;
`project.module.generate` l'écrit dans `engine_modules.rs` avec le choix du projet pour la cible, la marque de construction le porte (§3.6) et `memory.info` le rend. Un
banc sur un vrai téléphone publiera l'écart de vitesse dès qu'un appareil existe ; il ne change pas
le défaut sans une nouvelle décision. Test : `allocator_line_follows_target` (§12).

**mimalloc à la dernière 3.x publiée (DEC-154).** `core-L0` prend la version de la crate
`mimalloc` qui embarque la plus récente 3.x (au moins 3.4.1, qui corrige les nœuds mémoire et les
blocs de plus de 4 Gio, d'après l'étude, §2.1) et refait `cargo deny` ; s'il n'en existe pas encore,
il garde 3.3.2 et le dit. Le complément B1 de `prep-memoire` (A1 à A3 et A5 avec les deux versions,
machine au calme) publie l'écart ; une perte au-delà du bruit revient au mainteneur. Si `core-L0` prend
une version plus récente, le complément 2 (Q-A3 bis, le retour au système, §6.4) se rejoue avec les
deux versions (recommandation de la fiche, retenue).

**Les gros blocs d'octets rendus au système, sans `unsafe` (T-CPU-9, MUST).** Mesuré, mimalloc 3
ne rend rien tant qu'aucune page ne se libère (§6.4, question 11). Pour les gros tampons faits de
**types simples** (des octets ou des types `bytemuck::Pod` : les voies de publication de
`frame.md`, l'historique du journal, les tampons de copie), un `DirectBuffer<T>` prend sa mémoire
directement au système, par une mémoire anonyme de `memmap2` (`MmapMut::map_anon`, fonction sûre,
lue sur docs.rs, version 0.9.12, le 2026-11-18), et la vue typée par `bytemuck` (sûre parce que `T`
est `Pod`). Il la **rend au système à sa destruction** ou à l'étape `trim` de son propriétaire : un
retour sûr et prévisible, sans dépendre d'un fonctionnement interne de l'allocateur. Seuil :
`memory.block.direct_min_bytes` ; en dessous, un `FrameBuffer` ordinaire. **Limite écrite** : un
`Pool<T>` d'un type quelconque ne peut pas vivre dans un tel bloc sans `unsafe` (il faudrait
implémenter le trait d'allocateur, que Rust marque `unsafe`) ; les pools restent sur l'allocateur
global, et leur retour suit les voies de la question 11 (§6.4). **Mesuré d'abord** par B3 (étude,
§6) : allouer et libérer 1, 4, 16 et 64 Mio, empreinte lue par `/usr/bin/footprint`, temps par
appel ; règle : retenu si au moins 90 % de la mémoire est rendue et le coût dans le bruit du banc
d'allocation courant ; **« dans le bruit » se lit sur un cycle complet** (prendre, toucher, rendre) face au
même tampon pris à mimalloc, et la taille à partir de laquelle le bloc direct gagne, si elle existe,
devient la donnée du défaut de `memory.block.direct_min_bytes` (recommandation de la fiche du banc,
retenue). Sinon, `DirectBuffer` garde son interface et prend un `Vec` dessous : ses
utilisateurs ne changent pas. **À trancher par la mesure** (point C-M6 du §13, DEC-223) : le
défaut en attendant est le bloc direct au-dessus du seuil ; L3 écrit les deux dessous, et
`memory.block.direct_min_bytes = never` met tout tampon sur un `Vec`, si bien que la décision de
B3 est un changement de valeur. Tout `unsafe` pour cela n'est envisagé qu'après cette mesure et la
recherche écrite de DEC-083.

**Le pré-chauffage (T-CPU-10).** Un défaut de page dans les premières frames est un pic que rien
n'annonce. Le réglage `memory.prefault` (`off`, `arenas`, `arenas_and_pools` ; défaut
`arenas_and_pools`) fait **toucher les pages au chargement, par le thread qui s'en servira** :
chaque worker écrit, à sa création, la taille initiale de son arène puis la remet à zéro (deux
appels de bumpalo, sûrs) ; le propriétaire d'un pool écrit son premier bloc ; un `DirectBuffer`
est écrit par son propriétaire, et sous Linux il reçoit en plus le conseil « remplir pour écrire »
(`memmap2::Advice::PopulateWrite`, noyau 5.14 et suivants, sûr). Toucher par son propre thread
place aussi la page sur le nœud mémoire de ce thread (politique par défaut sous Linux, §3.14).
Mesure : B2, partie de `bench/alloc-frame` (`core-L9`) : défauts de page comptés sur 300 frames
(bloc `process` du rapport de mimalloc), avec et sans ; règle (DEC-194) : la décision se prend **plateforme par plateforme** ; le défaut ne passe à `off`
que sur la plateforme où B2 montre un gain dans le bruit, et reste allumé ailleurs, y compris là où B2
n'a pas encore tourné (le défaut du réglage est donc une règle sur le fait `os`).

**Les grandes pages, en réglage éteint (T-CPU-7 amendé, DEC-154).** `memory.huge_pages` (`off`,
`on` ; défaut `off`). Allumé : sous Linux, le conseil `HugePage` sur les `DirectBuffer` alignés sur
2 Mio (la réservation prend 2 Mio de plus d'adresses, jamais de mémoire résidente, pour s'aligner) ;
sous Windows, les pages larges de mimalloc, que demande ce qui lance le processus (la variable
d'environnement, comme le délai de purge de §6.4) et qui exigent un droit du système ; sous macOS,
iOS et Android, refusé avec sa raison (`memory.huge_pages_unavailable`). Ce que la machine de
mesure ne peut pas tester s'exécute en CI (T-CPU-16) : les règles du socle sur des pages de 4, 16
et 64 Kio, par des faits fournis ; l'appel du conseil sous Linux (accepté, ou refusé et dit).

**Le handle compact** (T-CPU-11) : réservé (§3.3) ; `bench/pool` mesure un témoin de 32 bits face à
notre handle de 64 bits (B6 : lecture et parcours à 1 024, 65 536 et 1 048 576 emplacements, objets
de 16, 64 et 256 octets) ; s'il gagne au-delà du bruit sur un cas sans en perdre un autre, un
amendement l'ajoute à `t3dd_base` et à `Pool<T>` ; s'il gagne sur certains cas et perd sur
d'autres, on combine avant de choisir (DEC-130) : un handle compact au choix par pool, comme la
forme à plat (`memory.pool.layout`). **À trancher par la mesure** (point C-M8 du §13) : en
attendant, le handle de 64 bits, seul.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Handles générationnels sans réutilisation possible d'une génération (§3.3), pools sans `Rc` ni `Arc` (§6.1), aucun ramasse-miettes : rien n'attend de marquage, donc aucun pic de frame périodique. | tests de `Pool` : un handle périmé ne lit jamais l'objet suivant, y compris au bout du compteur de génération ; revue : aucun `Rc`/`Arc` dans `t3dd_alloc` et `t3dd_base` |
| D2 | oui | Aucun verrou sur le chemin d'une frame : arène possédée par la boucle de chaque worker et prêtée à la tâche, compteurs atomiques sur des lignes séparées, journal à un anneau par thread écrivain (aucune ligne partagée entre écrivains). Les modules d'un même rang démarrent en parallèle, sur des sorties privées. | test qui écrit le journal depuis autant de threads que la machine a de cœurs, puis quatre fois plus ; banc annoncé `bench/journal` ; `bench/alloc-frame` de 1 worker à tous les cœurs ; test d'ordre de démarrage |
| D3 | oui | Les données qui traversent les étages vivent dans les `FrameBuffer` de l'emplacement de frame, jamais dans une arène de tâche ; aucune attente entre étages ne vient d'ici. | revue de `frame.md` contre §6.1 |
| D4 | oui | Quatre durées de vie, quatre types ; zéro allocation du tas global dans une frame en régime établi. | **C-2, test bloquant** (§12) |
| D5 | non | Sans objet ici : la réflexion est dans `ecs.md`. Ce design n'a ni réflexion à l'exécution ni génération de code avant compilation ; la liste des modules est un fichier versionné, produit hors du build. | `crate-graph` : aucun script de build dans nos crates |
| D6 | non | Sans objet : aucun pipeline. | — |
| D7 | non | Sans objet : aucun rendu. | — |
| D8 | non | Sans objet : aucune synchronisation GPU. | — |
| D9 | non | Sans objet : aucune logique de jeu interprétée. | — |
| D10 | oui | Ajouter ou retirer un module ne recompile pas le moteur ; seul le jeu se relie. | mesure « socle » et C-1 au rapport de P1 ; `dev.build_time.measure` sur `p1-simulation` avec et sans un module |
| D11 | non | Sans objet : pas d'éditeur en P1. | — |
| D12 | oui | `WorldPosition` en `f64` et `relative_to` pour le rendu relatif à la caméra ; `StableId` unique entre machines ; handles sur 64 bits prêts à être transposés par la réplication ; depuis DEC-136, `PlayerId` au socle, les compositions et les rôles d'un même programme, la place de `math.deterministic` (§3.12) | tests d'exactitude de `relative_to` loin de l'origine ; `prep-maths` M9 ; `engine_role_needs_what_it_needs`, `build_mark_reports_multiplayer_options` |
| D13 | oui | Aucune I/O dans une frame : le fichier du journal s'écrit dans une tâche de service ; la lecture de la pression aussi ; seconde passe : `WallClock::sample` n'est jamais lue dans une frame, git n'est appelé que par l'outil (§3.15), un appareil n'est attendu que par un fil « périphérique » (§3.13). | test : le service du journal n'est jamais une tâche du graphe de frame ; revue |
| D14 | oui | Quatre petites crates de plus (dont un outil) plutôt qu'un socle gros ; `t3dd_base` sans dépendance du moteur et avec une seule dépendance tierce (`quanta`, Q-D1) ; génériques limités aux conteneurs ; la façade ne dépend d'aucun module ; les maths enveloppées n'exposent que ce qui sert. | mesure « socle » publiée ; `crate-graph` (socle → module refusé) |
| D15 | oui | Aucune attente bloquante ni appel au système dans une frame depuis ce socle ; le vidage des caches et l'allumage d'un module passent au point de service ; un pool grandit d'un bloc, sans déplacer ses objets (§6.2). | C-2 ; revue ; `bench/alloc-frame` publie la régularité des frames avec un `memory.trim` par seconde |
| D16 | oui | Rien ne bouge quand rien ne change (§6.6) ; un module éteint ne coûte rien : aucun système, aucune mémoire ; un jeu solo qui ne prend pas le réseau n'embarque aucune des options du multijoueur, et la marque de construction le prouve (§3.12) ; seconde passe : un module bloqué faute de matériel n'a ni système ni mémoire, comme un module éteint, et dit pourquoi (§3.2) ; les types du temps rationnel ne coûtent rien à une cadence entière (§3.13) | test « module éteint » (§12) ; `blocked_module_says_why` ; `prep-temps-rationnel` ; C-5 (`frame.md`) ; `build_mark_reports_multiplayer_options` ; `bench/session-solo` (`frame.md`) |

Défauts locaux relevés par les specs :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `MEM-F1` allocateur général par défaut, frame hors rendu comprise | durée de vie exprimée par le type, partout (§6.1) | C-2 |
| `MEM-F2` le sort d'un tableau dépend de l'opération | une seule opération pour vider, qui garde la capacité (§6.2) | test : aucune opération publique des conteneurs gardés ne libère, sauf `release_capacity` |
| `MEM-F3` libération croisée en rafale sous verrou de classe | allocateur global mimalloc (libération distante par listes de page) ; les arènas ne libèrent pas objet par objet | `prep-memoire` A2 : correcte ; vitesse dans le bruit sur la machine chargée (§12), à relire sur machine calme |
| `MEM-F4` plusieurs générations d'allocateur, choix par option de build | un seul allocateur global, version fixée par le **repli** de la règle de Q-A2, A2 étant illisible sur la machine chargée : **la 3** (§12 ; question 10 du §13), aucun repli silencieux à l'exécution ; celle qui tourne se lit par `memory.status` | `prep-memoire` A1, A2 ; commande |
| `MEM-F5` suivi par étiquette hors finale, coûteux | §6.5 | test « zéro opération de comptage par frame » ; présent dans le build livré |
| `MEM-F6` pile mémoire sans protection hors portée | la durée de vie est vérifiée par le compilateur (§6.1, essai compilé) | un test de compilation qui doit échouer (référence qui survit à la tâche) |
| `MEM-F7` allocation en ligne massive sans budget | `InlineVec<T, N>` seulement là où N est une borne du domaine, jamais pour « éviter une allocation » ; revue | revue de conformité |
| `MEM-F8` ensemble par défaut à chaînage | `FastMap` : adressage ouvert, hachage `rustc-hash` (Q-F1) | `prep-memoire` F : 1,7 à 6,9 fois la table de la bibliothèque standard (§12) |
| `MEM-F9` noms internés sous verrous, créés à la volée | internement hors frame, lecture sans verrou (§3.4) | test C-2 : aucun internement dans la fenêtre |
| `MEM-F10` index de 32 bits signés | `u32` pour les handles, `usize` ailleurs, conversions vérifiées | revue |
| `MEM-F11` grandes allocations sans cache sur Mac | les données de frame ne demandent plus rien au tas en régime établi (§6.2) ; l'allocateur global garde ses segments | `bench/alloc-frame` ; `prep-memoire` A3 et B : bumpalo **0** allocation du tas global par frame une fois chaude, à toutes les charges de B (§12) ; A3 autour du seuil de 128 Kio, mimalloc 3 dans le bruit face au système (5,3 contre 7,6 µs par cycle à 8 threads) |
| `MEM-F12` un nœud par message dans les files | `BoundedQueue` à tableau fixe | test : 10⁶ messages, zéro allocation |
| `MEM-F13` table à chaînage, surcoût par élément | `FastMap` | `prep-memoire` F (§12) |
| `MEM-F14` pression lue mais inexploitée | §6.4 | test : pression simulée par `memory.pressure.simulate`, étape `trim` de chaque module en marche appelée |
| `BLD-F1` en-têtes publics larges : un changement du socle recompile presque tout | `t3dd_base` sans dépendance du moteur, une seule dépendance tierce (`quanta`, Q-D1), API stable et sans générique lourd ; dépendances publiques déclarées et contrôlées (`public-deps`) ; la mesure « socle » est léguée à ce design | mesure « socle » de `dev.build_time.measure` (§12), publiée au rapport de P1 ; aucun seuil promis avant cette mesure, le rapport en propose un au mainteneur (DEC-111) |
| `BLD-F2` génération de code de réflexion, étape séparée et bloquante | aucune étape avant compilation : la réflexion par macros dérivées (`ecs.md`) ; la liste des modules générée par une commande, versionnée, jamais pendant le build (EX-7) | `crate-graph` : aucun script de build sans justification ; `project.module.check` |
| `BLD-F4` cycles tolérés | aucun, y compris entre modules (`requires` sans cycle) | `crate-graph` |
| `BLD-F9` règles de build en code | métadonnées de module en données, lues sans rien exécuter | `project.module.check` |
| `BLD-F10` chargement séquentiel, listes écrites à la main | §3.6, §3.7 | test d'ordre ; temps de démarrage publié |
| `BLD-F11` éditeur modulaire, comportement différent du jeu | une seule liaison, statique ; les mêmes modules dans l'éditeur du projet et dans son jeu | renvoi P3b |
| `BLD-F6` rechargement à chaud fragile, rappels incohérents selon le scénario | renvoi P7 (`code-de-jeu.md`) ; ce design pose déjà la moitié qui en dépend : six étapes, les mêmes au démarrage, à l'allumage et au rechargement (§3.7) | test d'ordre et d'échec (§12) ; P7 |
| `BLD-F7` itération à chaud limitée à un système | renvoi P7 ; DEC-099 : tout ce que pose ce design compile et se teste sur les trois systèmes | CI sur les trois systèmes ; P7 |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-1` SoA, alignement, pas de faux partage | MUST | oui (pour ce socle) | `CacheAligned` à 128 octets ; un anneau de journal par thread ; lots SoA dans `t3dd_math` si la mesure les garde. Le SoA de l'ECS : `ecs.md` | mesurable |
| `T-CPU-2` SIMD sur les boucles chaudes, repli scalaire | MUST | oui, par la mesure | NEON par glam en `f32` ; lots `wide` selon Q-M3 ; repli scalaire : `glam` `scalar-math` et `wide` hors SIMD | mesurable (NEON) ; spécifiée seulement (AVX2) |
| `T-CPU-3` mimalloc, arènas par frame (bumpalo), pools par type (amendé, DEC-153, DEC-154) | MUST | oui | §6 ; dernière 3.x de mimalloc ; allocateur du système sous iOS, iPadOS et Android, choisi par cible et réglable (`memory.allocator`, §6.7) | mesurable (macOS) ; conçu sur téléphone |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | non ici | `ordonnanceur.md` ; ce design fournit le contrat des arènes de tâche | adaptée |
| `T-CPU-5` files sans verrou, pas de mutex sur le chemin d'une frame | MUST | oui | journal, compteurs, arènas (§5) | mesurable |
| `T-CPU-6` pas fixe et interpolation | MUST | en partie | types de temps entiers, interpolation dans `t3dd_math` (M10) ; la boucle : `frame.md` | mesurable |
| `T-CPU-7` grandes pages (amendé, DEC-154) | SHOULD | oui, éteint par défaut | `memory.huge_pages` ; conseil `HugePage` sous Linux, pages larges de mimalloc sous Windows, refus dit ailleurs ; tests de CI (§6.7) ; P4 pour les tas d'assets | spécifiée seulement ici (aucune grande page pour un programme sur Apple Silicon) ; testée en CI |
| `T-CPU-8` changements d'état différés | SHOULD | non ici | `ecs.md` | mesurable |
| `T-LAT-6` aucune allocation système, I/O ni compilation dans une frame | MUST | oui | §6.6 ; services hors du graphe | mesurable |
| `T-PIL-1` registre de commandes unique | MUST | oui (ses commandes) | §9 ; registre : `commandes.md` | mesurable |
| `T-PIL-2` mode sans fenêtre | MUST | oui | la façade démarre sans aucun module de fenêtre (hôte « serveur » ou `p1-simulation`) | mesurable |
| `T-PIL-3` test de parité | MUST | oui (ses commandes) | ses commandes entrent dans le test de `commandes.md` | mesurable |
| `T-REG-1` registre de réglages unique | MUST | oui (ses réglages) | §9 ; registre : `reglages.md` | mesurable |
| `T-REG-3` test de couverture des réglages | MUST | oui (ses réglages) | ses réglages entrent dans le test de `reglages.md` | mesurable |
| `T-NET-1` réseau : serveur dédié sans fenêtre, plusieurs programmes d'un même jeu | SHOULD (P9) | préparé (DEC-136) | compositions, hôte `Server`, rôles, `PlayerId`, marque de construction des options (§3.12) | spécifiée seulement en P1 ; mesurable avec P9 et P9b |
| `T-BUILD-2` niveaux de CPU | MUST (P0) | information | `prep-maths` Q-M6 mesure `apple-m1` face à `apple-m2` pour P7 (DEC-096) ; amendé (DEC-154) : le niveau x86-64-v3 livré à côté du niveau de base et choisi au lancement (§3.14) | mesurable (Apple) ; spécifiée (x86-64-v3) |
| `T-CPU-9` gros blocs rendus au système par une voie sûre (seconde passe) | MUST | oui | `DirectBuffer<T: Pod>` sur `memmap2`, rendu à la destruction et au `trim` ; limite écrite pour les pools (§6.7) | à mesurer : B3 |
| `T-CPU-10` pré-chauffage des arènes | SHOULD | oui | `memory.prefault`, pages touchées par le thread qui s'en sert (§6.7) | à mesurer : B2 (`bench/alloc-frame`) |
| `T-CPU-11` handle compact de 32 bits | SHOULD | réservé | n'entre que si `bench/pool` (B6) le justifie (§3.3, §6.7) | à mesurer : B6 |
| `T-CPU-12` `fearless_simd` au banc des maths | SHOULD | au banc seulement | complément de la rotation de `prep-maths` (B5) : séries M1, M5 à M9, `f32` et `f64`, quatre tailles ; adopté seulement s'il gagne (§3.14, §12). **NEON seul ne clôt pas la question** : son intérêt est le choix du jeu d'instructions à l'exécution sur x86-64 ; B5 décide pour ARM, la décision pour x86-64 attend une machine x86-64 (conçue, non mesurée), et `wide` avec les deux niveaux de build reste d'ici là | NEON mesurable ; x86-64 conçu |
| `T-CPU-13` `deterministic` fige les chemins de calcul | MUST | oui | même largeur de lot quelle que soit la machine, aucune multiplication-addition dont l'arrondi dépend du matériel, un seul chemin pour les fonctions transcendantes ; test de CI sur aarch64 et x86-64 (§12, ci-dessous) | test de CI |
| `T-CPU-14` latences du journal par centile | SHOULD | oui | `bench/journal` : p50, p99, p99,9, 1, 4 et 8 écrivains, un lecteur qui suit (§3.5) | à mesurer : B4 |
| `T-CPU-15` troisième puits de profilage | SHOULD | réservé | le puits de la plateforme (Instruments, Perfetto, PIX) derrière l'interface de `t3dd_profiling` ; place et test du puits éteint en P1, branchement en P2 (`workspace.md` §15.17) | test de coût nul |
| `T-CPU-16` ce que la machine de mesure ne peut pas tester, en CI | SHOULD | oui | pages de 4, 16 et 64 Kio par faits fournis, grandes pages sous Linux, calcul identique entre architectures (§12) | tests de CI |
| `T-BUILD-4` temps de build | SHOULD | oui (par `workspace.md`) | éditeur de liens du système sous macOS, `lld` sous Windows et Linux, `wild` en option documentée sous Linux ; frontal parallèle et Cranelift remesurés sur le vrai code de P1 ; unification des options lue par `cargo build --timings` (B7, `workspace.md` §15.10) | mesurable (macOS) ; Linux conçu |
| `T-IO-3` identité d'asset indépendante du chemin | MUST (P1, P4) | oui (le type) | `AssetId` de 128 bits dans `t3dd_base` (§3.3) ; création et rangement avec l'architecte de P4 (§3.15) | test de forme textuelle ; collision et index : P4 |
| `T-MON-1`, `T-MON-2` positions `f64` absolues, une seule réduction vers `f32` relative à la caméra, matrices en double sur le processeur (troisième passe) | MUST | oui | `WorldAffine`, `camera_relative` (§3.16, point 1) ; la clé de cellule : `ecs.md` ; le repère de cellule sur la carte graphique : P3, P6 | `camera_relative_error_bounded` |
| `T-MON-7`, `T-EFX-25`, `T-ECS-6` un seul générateur à compteur, identique sur toutes les architectures (troisième passe) | MUST | oui | `t3dd_math::draw`, Philox 4×32-10, sans état (§3.16, point 2) ; ses usages : `ecs.md`, P6, P6b | `counter_random_matches_fixture` (valeurs publiées), étape `xarch-identity` |
| `T-NON-37` aucun générateur à état partagé, ni dans un shader (troisième passe) | à ne pas faire | tenu | la fonction est sans état ; P6b écrit la même dans ses shaders | test de P6b contre ces valeurs |
| `T-AUD-2` file un-à-un sans attente, offerte par le socle, dans les deux sens (troisième passe) | MUST | oui | `SpscRing` sur `rtrb` (§3.4, §3.16 point 4) | `spsc_ring_never_waits_nor_allocates`, `spsc_round_trip_returns_ownership` |
| `T-JEU-3`, `T-JEU-6` contrat de module rechargeable : `stop` rend tout, `declare` rejouable, empreinte de chargement (troisième passe) | MUST | oui (le contrat) | §3.16, point 5 ; le rechargeur : P7 | `module_restart_leaves_nothing`, `declare_replays_identically`, `load_fingerprint_mismatch_refused_readably` |
| `T-JEU-8`, `T-BUILD-1` amendé : panique attrapée par système, jeu livré compilé avec le déroulement (troisième passe) | MUST ; statut M pour P0, S pour le code de jeu | ailleurs | `ordonnanceur.md` §3.24 ; profil `game-release` : `workspace.md` §15.18 | `prep-panne-systeme` |
| `T-EDI-20` niveaux d'accès par classe d'effet (DEC-209, DEC-210 ; troisième passe) | MUST | oui (le rattachement) | les droits d'une extension isolée (`ExtensionTrust::IsolatedWasm`) **sont** l'échelle de T-EDI-20 tenue par `commandes.md` ; `ExtensionApiRange`, `ExtensionTrust` (§3.16, point 6) ; l'assistant, l'historique et les captures : sans objet ici (P8, P8c) | `extension_types_text_stable` |
| autres lignes T-EDI de P1 (`T-EDI-3`, `T-EDI-4`, `T-EDI-5`, `T-EDI-12`, `T-EDI-14`) | MUST | sans objet ici | commandes, historique, inspecteur, session : `commandes.md`, `ecs.md`, `scene.md` ; l'éditeur jamais dans un jeu livré (DEC-207, §3.16 point 6) | — |
| `T-WEB-1` cible du navigateur contrôlée par analyse statique ; `T-WEB-2` profil web à `panic = "abort"` ; `T-WEB-3` fils fournis, zéro fil de travail ; `T-WEB-6` budget par classe d'appareil, arènes réutilisées, plafond de 4 Gio ; `T-WEB-7` rien ne bloque le fil principal (troisième passe, chemins 1 et 2, DEC-211, DEC-212, DEC-215) | MUST | oui (le socle) | §3.16, point 8 ; `ordonnanceur.md` §3.24 point 6 ; `workspace.md` §15.18 | `memory_budget_follows_device_class`, `allocator_trim_refused_where_memory_never_shrinks` ; étape `web-target` |
| `T-NON-62` fonder un design sur Memory64 ; `T-NON-64` `std::fs`, `std::thread` ou l'horloge système dans une crate centrale ; `T-NON-68` un compilateur de nuit hors de l'outil d'export web (troisième passe) | à ne pas faire | tenu | §3.16 point 8 : aucune structure ne suppose plus de 4 Gio ; l'étape `web-target` refuse ces appels ; le compilateur de nuit n'est que dans l'outil d'export (`workspace.md` §15.18) | étapes `web-target`, `toolchain-isolation` |
| `T-NON-30` origine du monde déplacée par défaut ; générateur de bibliothèque pour la génération ; chaque cellule qui monte le plancher (troisième passe) | à ne pas faire | tenu | positions `f64` absolues, une seule réduction (§3.16 point 1) ; un seul générateur à compteur (§3.16 point 2) ; l'origine `BatchOrigin::Cell` ne monte pas le plancher (`ecs.md`, `frame.md` §3.17) | `counter_random_matches_fixture`, `camera_relative_error_bounded` |
| `T-UI-2`, `T-EFX-27` modules de l'interface et des effets au choix, serveur sans effets (troisième passe) | MUST | oui (les noms) | §3.2, §3.16 point 3 ; l'étape d'interface : `frame.md` §3.17 | contrôle des hôtes (`dev.crate_graph.check`) |
| `T-FILM-1` temps du cinéma posé dès P1 | MUST | oui (types) | `Rate`, `RationalTime`, `Timecode` avec images sautées, `WallTime` (§3.13) ; la source d'horloge extérieure : `frame.md` §3.16 | `prep-temps-rationnel` |
| `T-FILM-10` espace colorimétrique déclarable dès P1 | MUST | oui (étiquette) | `ColorSpace` (§3.13) ; opérateurs, OpenColorIO et ACES en P3c, dans `t3dd_math` | test de forme ; conformité des transformations en P3c |
| `T-CAO-9` unités photométriques déclarables dès P1 | SHOULD | oui (étiquette) | `PhotometricUnit` (§3.13) ; profils IES et ciel physique en P3c et P10 | test de forme |
| `T-PV-3` code temporel avec images sautées, sans bibliothèque LGPL | MUST | oui (le type) | `Timecode` et ses conversions exactes (§3.13) ; la lecture et l'écriture du code audio (LTC), en Rust sûr, en P9c | `timecode_drop_frame_roundtrip` (10⁶ valeurs) |
| `T-CAO-4` grandes maquettes : positions `f64`, rendu relatif à la caméra | MUST | fourni | `WorldPosition` et `relative_to` (§4) ; la projection partielle : `ecs.md`, `scene.md` | `prep-grande-maquette` (`ecs.md`) |
| `T-PHY-6`, `T-ANI-14` empreintes et état de classe A identiques entre x86-64 et arm64 | MUST | fourni | les maths sous `deterministic` (§3.12) ; leur usage : `ecs.md`, P5, P6b | `deterministic_values_match_fixture` (CI) |
| `T-CAO-5` métadonnées libres et `source_key` | SHOULD | sans objet ici | `scene.md` | — |
| `T-IA-8` IA des PNJ système d'autorité | MUST | sans objet ici | `frame.md` §3.16, `ecs.md` ; ici, les modules `npc`, `nav`, `crowd`, `npc_behaviors` (§3.2) | — |
| `T-ECS-6`, `T-ECS-7` calcul identique pour ce qui est prédit ; niveau x86-64-v3 | MUST, SHOULD | fournis ici | les fonctions de `t3dd_math` sous `deterministic` ; les deux niveaux de build (§3.14) ; leur usage : `ecs.md` | test de CI |

Aucune technique MUST du chantier n'est en écart du fait de ce design ; T-CPU-4, T-CPU-6
et T-CPU-8 sont portées par leurs designs.

### État de l'art

Recherches du 2026-11-17.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| mimalloc version 3 (défaut de la crate `mimalloc` 0.1.52 ; 3.3.2 embarquée ; amont en 3.5 et plus en 2026) | https://raw.githubusercontent.com/microsoft/mimalloc/main/readme.md ; version lue dans `libmimalloc-sys` 0.1.49 | moins de mémoire gardée, purge différée | **oui, par le repli de la règle de Q-A2** (A2 illisible) ; mesurée : plus rapide que la 2 sur les petits blocs (16 et 64 octets), de 22 à 25 % à 1 thread et de 19 à 24 % à 4 threads (dans le bruit à 64 octets libérés dans l'ordre à 4 threads), mais 1,3 fois plus lente à 1 Kio sur un thread et 5 fois à 8 threads ; ne rend rien en 5 s (questions 10 et 11 du §13) | `prep-memoire` Q-A2, Q-A3 (§12) |
| allocateur « xzone » du système (isolation par type, étiquettes mémoire matérielles sur les puces qui en ont) | https://cs.iossec.tech/libmalloc/latest/source/doc/xzone_malloc.md | sécurité ; vitesse inconnue ; pas d'étiquetage matériel sur le M2 | non : mesuré comme « allocateur du système » (la table des zones de `vmmap` ne montre que `DefaultMallocZone`, sans dire laquelle sert), 4,6 à 6,8 fois plus lent que mimalloc 3 de 64 octets à 1 Kio à 8 threads (hors du bruit, sauf à 256 octets libérés dans l'ordre), ne rend rien non plus | `prep-memoire` Q-A1 (§12) |
| snmalloc (Microsoft Research ; crate `snmalloc-rs` 0.7.6) | https://github.com/microsoft/snmalloc ; source lue dans `snmalloc-sys` 0.7.6, sa couche Apple (`pal_apple`) | rend la mémoire dès la libération ; libération distante par messages | **non retenu en P1** (hors de la stack imposée, bibliothèque C++ construite par `cmake`, temps de build non mesuré) ; mesuré comme référence : aussi rapide que mimalloc 3 sur les petits blocs, 6 fois plus rapide à 1 Kio à 8 threads, 99,4 % du Gio libéré rendu à l'empreinte dès la libération ; mais **2,3 à 2,8 fois plus lent** sur un tampon qui croît jusqu'à 64 Mio (A3, hors du bruit de 1 à 12 threads) : il rend à chaque libération et redemande ensuite (question 10 du §13) | `prep-memoire` A1 à A6 (§12) |
| lecture du compteur système du processeur (`quanta` 0.13) | https://docs.rs/quanta/0.13.0/quanta/ ; source lue, `src/clocks/counter.rs` | une lecture d'horloge 13 fois moins chère | **oui, pour le chronomètre d'un fil seulement** (Q-D1 revue, amendement 3, DEC-228) ; plus pour l'horloge des instants : lue sans barrière, elle recule entre fils (jusqu'à 959 ns) | `prep-memoire` D1 : 1,29 contre 17,28 ns (§12) ; essai de DEC-228 |
| lecture ordonnée du compteur (barrière `isb` avant `cntvct_el0`, registre auto-synchronisé `cntvctss_el0` d'Armv8.6 ; `lfence` avant `rdtsc`) | https://lkml.iu.edu/hypermail/linux/kernel/2108.1/01019.html ; https://www.felixcloutier.com/x86/rdtsc (lus le 2026-11-20) | le compteur rapide, ordonné entre fils | **non** : de l'assembleur en ligne, donc `unsafe` et une crate-frontière (DEC-083, DEC-228) ; la bibliothèque standard, par l'horloge du système, tient l'ordre sans `unsafe` chez nous | essai de DEC-228 (aucun recul avec `std`) |
| hachage rapide sans graine (`rustc-hash` 2, le hachage du compilateur Rust) | https://docs.rs/rustc-hash/2.1.3/rustc_hash/ | recherches 1,3 à 1,75 fois plus rapides que `foldhash` sur les clés de 32 octets | **oui** pour les clés choisies par le moteur (Q-F1) ; pour les clés venues de l'extérieur, `foldhash` à graine tirée de l'entropie, ou SipHash face à un attaquant du réseau (§3.4) | `prep-memoire` F (§12) |
| arènes à portées vérifiées par le compilateur (`bump-scope` 2.4) | https://docs.rs/bump-scope/latest/bump_scope/ | marques sûres | non : la portée vient déjà de l'emprunt de l'étape (§6.1) ; mesurée comme témoin : 14 à 17 % plus lente que bumpalo par objet de 16 octets, hors du bruit, dans le bruit ailleurs | `prep-memoire` partie B (§12) |
| formatage différé du journal (`defmt`, Quill) ; un anneau par thread écrivain (Quill aussi tient une file par thread) | §3.5 | aucune mise en forme, allocation ni dispute chez l'écrivain | oui ; Q-G1 mesuré **dans le bruit au sens de DEC-103**, repli de la règle : l'anneau ; ses quartiles ne recouvrent pas ceux de la file partagée, mais il perd 16 et 53 % des enregistrements à 8 et 12 écrivains à pleine vitesse (§3.5) | test « journal sans allocation » ; `prep-memoire` Q-G1 (§12) ; `bench/journal` |
| glam 0.34 et sa voie NEON | source de glam 0.34.3, `src/f32/neon/` | SIMD sans code à nous | oui pour `f32`, par la mesure | `prep-maths` |
| SIMD portable de la bibliothèque standard | https://github.com/rust-lang/rust/issues/86656 | — | non : toujours instable en 2026 | — |
| intrinsèques sûres de `core::arch` dans une fonction à `target_feature` (Rust 1.87 et suivantes) | notes de version de Rust 1.87, https://blog.rust-lang.org/2025/05/15/Rust-1.87.0/ (lues le 2026-11-17) | NEON à la main sans `unsafe` | plus tard : seulement si `wide` manque une opération, mesure à l'appui | `prep-maths` Q-M3 |
| dépendances publiques et privées dans Cargo | https://rust-lang.github.io/rust-project-goals/2026/pub-priv.html | contrôle d'EX-2 par le compilateur | plus tard : instable ; métadonnées d'ici là | — |
| pression mémoire exploitée par les navigateurs | Chromium et Firefox, §6.4 | caches vidés avant l'alerte du système | oui | test de pression simulée |
| Un même projet donne plusieurs programmes selon le rôle (client, serveur, les deux), le contenu choisi par rôle (Unity 6, « Multiplayer roles » du paquet Dedicated Server : rôles Client, Server, Client/Server, ce dernier par défaut) ; DEC-136 | https://docs.unity3d.com/Packages/com.unity.dedicated-server@1.0/manual/multiplayer-roles.html (lu le 2026-11-18) ; étude `docs/references/etude-multijoueur.md`, « Le serveur : le créer » | un seul code de jeu, un serveur sans rendu | **oui, et au-delà** : le choix se fait par modules (DEC-101), vérifié sur le graphe du programme serveur (`server_graph_refuses_client_module`) et sur le binaire par la marque de construction ; un jeu solo n'a pas même le code des options du multijoueur, et le rôle est un réglage pilotable (`engine.role`) | `server_graph_refuses_client_module` ; `bench/session-solo`, partie « binaire » |
| Seconde passe (2026-11-18), étude `docs/references/etude-p1-socle-memoire.md`, sources qu'elle cite : allocateur du système sur les téléphones à marquage matériel de la mémoire (Android : attribut `android:memtagMode` ; Apple : protections actives avec les allocateurs du système) | étude, §2.1 et §4.2 | la protection matérielle, au prix d'une vitesse non mesurée | **oui** sur iOS, iPadOS et Android (DEC-153, §6.7) | banc sur appareil, quand un appareil existe |
| mémoire anonyme sûre de `memmap2` 0.9.12 (`MmapMut::map_anon`, conseils `HugePage` et `PopulateWrite` sous Linux) | https://docs.rs/memmap2/latest/memmap2/struct.MmapMut.html et `enum.Advice.html`, lus le 2026-11-18 | rendre au système, au moment voulu, ce que l'allocateur garde | **oui**, pour les types `Pod` seulement (§6.7) | B3 |
| `fearless_simd` 1.0 (septembre 2026) : choix du jeu d'instructions à l'exécution | étude, §2.8 (dépôt de linebender ; licence de la 1.0 non vérifiée par l'étude) | un seul binaire qui prend AVX2 là où il existe | au banc seulement (DEC-154) | B5 |
| latences d'un journal publiées par centile avec un lecteur qui suit (méthode du README de Quill) | étude, §2.7 | dire le coût d'un appel normal, pas seulement à saturation | **oui** (§3.5) | B4 |
| temps rationnel et code temporel avec images sautées dans les outils de montage (OpenTimelineIO, Apache-2.0 : instant = valeur entière et cadence) | étude `etude-usages-hors-jeu.md`, §2.1 et §4.4 | aucune dérive face à une vidéo à 29,97 | **oui**, types à nous (§3.13) ; aucune dépendance | `prep-temps-rationnel` |
| éditeur de liens `lld` par défaut sous Linux depuis Rust 1.90 ; `wild` (Linux seulement) ; frontal parallèle en voie de stabilisation | étude, §2.12 | build incrémental plus court | `lld` et l'éditeur du système, déjà ; `wild` en option documentée ; frontal parallèle remesuré (DEC-154) | B7 (`workspace.md` §15.10) |

### Notions tirées de Trillion3D

`docs/regles/11-trillion3d.md` n'attache aucune étude à ce design ; deux notions servent
quand même, lues dans leurs sources :

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Des modules qu'on éteint : un module éteint est gratuit, ne récupère aucun code, et une demande qui le vise est refusée avec un code (`docs/references/trillion3d-niveaux-de-rendu.md`, « Modules ») | **dépassé** : en natif, un module non choisi n'est même pas compilé ; un module éteint n'a aucun système ni mémoire ; la réponse « éteint » est un code stable (`commandes.md`) | test « module éteint » ; `project.module.check_presence` |
| Un module actif par défaut que l'hôte peut couper (le module de mesure du matériel, même étude) | **retenu** : `active-by-default` par module, que l'auteur retire | `project.create` : test du jeu par défaut |
| La bibliothèque de maths calcule au bit près comme le moteur web (source, `packages/math/rust`) | **non retenu dans le cœur** (DEC-122) : l'égalité au bit près avec le web se traite à l'export (`export-web.md`, P8b) ; du moteur web, le cœur ne prend que quatre **méthodes** plus rapides hors du bruit, réécrites sous nos noms (§3.11.4) | `prep-maths` Q-M1 (vitesse) ; Q-M2 gardée comme information pour l'export |

**Ce que la bibliothèque de maths de Trillion3D tiendrait d'Unreal (DEC-071, T3D-10).** Vérifié
le 2026-11-17 au commit `4daee7ff4c` : aucune étude du dépôt ne la couvre ; une recherche dans
tout son source (code, manifeste, documentation) ne trouve ni le nom d'Unreal ni aucun de ses
noms de types ou de modules ; les origines qu'elle déclare sont des algorithmes publics — les
fonctions transcendantes de fdlibm (Sun Microsystems), les générateurs xorshift, le hachage
Murmur3, la suite de Sobol brouillée d'Owen, la normale de Newell. Elle se range donc « du
mainteneur » au sens de DEC-073, ce que dit déjà DEC-077 (« la lecture n'a rien trouvé
d'Unreal »). Aucun code n'en entre (DEC-122) : seules quatre méthodes, procédés publics du
métier, sont réécrites chez nous (§3.11.4, « Les méthodes réécrites »), et la relecture de
conformité de L2 vérifie, méthode par méthode, que rien de ce qu'elle tiendrait d'Unreal
n'entre (DEC-071). Ses fonctions de fdlibm n'entrent pas.

### Export web

Deux chemins (DEC-215) : au **chemin 1**, le projet est converti vers Trillion3D et seule la logique de
jeu en Rust est compilée en WebAssembly (DEC-041) ; au **chemin 2**, notre moteur entier tourne dans le
navigateur (`export-web-webgpu.md`).

| Fonction du système | Chemin 1 : par Trillion3D (DEC-215, principal) | Chemin 2 : notre moteur avec WebGPU (DEC-215, P8b) | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| Modules choisis | gardée, réduite | gardée, bridée par le navigateur | chemin 1 : chaque module choisi correspond à un module de Trillion3D ou à rien, l'export dit d'avance ceux qui sont perdus (T3D-8) ; chemin 2 : un module bloqué là où le navigateur n'a pas la capacité (DEC-142) |
| Maths | gardée | gardée | chemin 1 : le cœur ne garantit pas l'égalité au bit près avec le moteur web (DEC-122), l'export la traite (`export-web.md`), Q-M2 dit d'avance quels calculs diffèrent ; chemin 2 : nos maths, `simd128` |
| Tirage à compteur (`t3dd_math::draw`) | gardée | gardée | entier seulement : les mêmes bits qu'en natif (§3.16 point 2) ; joué sur `wasm32-wasip1` par `xarch-identity` |
| Allocateur global, arènes, pools | réduite | gardée, bridée | chemin 1 : le module de jeu a l'allocateur de sa cible, arènes et pools restent du Rust ; chemin 2 : arènes réutilisées, jamais rendues, budget par classe d'appareil, plafond de 4 Gio, rien sur Memory64 (§3.16 point 8) |
| Pression mémoire, retour au système | perdue | perdue | la mémoire WebAssembly ne diminue pas : `memory.returns_to_system` est faux, le service de rendu est coupé |
| Journal | réduite | réduite | vers la console du navigateur, formaté côté page |
| Compteurs par étiquette | gardée si branchée | gardée | chemin 1 : lus par le SDK de Trillion3D si l'export les branche, sinon perdus et signalés ; chemin 2 : lus par nos commandes |
| Rôles, compositions, `math.deterministic` (DEC-136) | réduite | réduite | la page joue le rôle `solo` ou rejoint une partie selon ce que le moteur de la page sait faire ; le programme serveur n'est pas une sortie web ; `math.deterministic` y est prouvé à P8b (§3.12) |

## 9. Surface de commande

Les noms sont ceux que `commandes.md` arrête (§9.2, grammaire du §9.3). La classe d'effet
est celle de son §3.4. Toutes rendent l'enveloppe `t3dd.result.v1` (PIL-6). **Qui
déclare** : la façade pour `journal.*`, `memory.*`, `error.*`, `name.*`, `engine.*` et
`profiling.status` ; `t3dd_module` pour `module.*` ; l'outil `t3dd` pour `project.*`
(jamais dans un hôte).

| Commande ou requête | Classe | Arguments | Résultat | Effet | Événements émis |
|---------------------|:---:|-----------|----------|-------|-----------------|
| `memory.status` | `observe` | — | résident, total par étiquette, non étiqueté ; mémoire physique et permise, et pour chaque fait de la machine s'il est lu, pris par défaut (et pourquoi) ou donné (§6.3) ; `footprint: unavailable` avec sa raison (§6.4) | aucun | — |
| `memory.info` | `observe` | — | allocateur global : nom, version, statistiques (`stats_json`) | aucun | — |
| `memory.tag.list` | `observe` | `module` (option) | par étiquette : octets réservés, utilisés, plus haut niveau, blocs | aucun | — |
| `memory.arena.list` | `observe` | — | par worker : taille, plus haut niveau, remises à zéro | aucun | — |
| `memory.pool.list` | `observe` | `tag` (option) | capacité, blocs, vivants, croissances, générations retirées | aucun | — |
| `memory.trim` | `control` | `scope` (`arenas`, `pools`, `buffers`, `all` ; et `allocator` : le coup de pouce de la question 11 (a), DEC-129, écrit par L3, qui rend au système ce que l'allocateur global garde, après les autres portées ; refusée avec le code `memory.release_unavailable`, qui dit pourquoi et nomme le réglage, tant que `memory.release.on` vaut `never` — son défaut jusqu'à la mesure, point C-M4 du §13 — ou là où la mémoire ne revient jamais au système), `dry_run` | octets rendus, par propriétaire ; pour `allocator`, l'empreinte avant et après quand elle se lit | vide les caches au point de service (§6.4) ; aucune donnée perdue | `memory.trimmed` |
| `memory.pressure.get` | `observe` | — | niveau courant, lu ou simulé, source de la lecture (§6.3), historique récent | aucun | — |
| `memory.pressure.simulate` | `control` | `level` (ou `none` pour rendre la lecture réelle) | niveau appliqué | **alias** de `setting.fact.simulate` sur le fait `memory.pressure` (§6.4) : une seule valeur simulée, que voient le vidage des caches et les réglages ; développement seulement | `memory.pressure.changed`, `setting.fact.changed` |
| `journal.read` | `observe` | `after` (numéro), `level`, `channel`, `limit`, `subject` (seconde passe : un handle ou un pas, §3.5) | enregistrements formatés, numéros, trous (pertes) par niveau | aucun ; lecture sans verrou partagé avec la frame | — |
| `journal.channel.list` | `observe` | — | canaux, niveau effectif, module | aucun | — |
| `journal.clear` | `control` | `dry_run` | numéro de la nouvelle marque de lecture | **n'efface rien** : avance la marque de lecture ; `journal.read` sans `after` part de cette marque, `journal.read {after}` lit toujours ce que l'historique garde ; les numéros continuent | `journal.cleared` |
| — abonnement | — | `event.subscribe` sur le sujet `journal.record` (`commandes.md`) | enregistrements, trous | aucun coût sans abonné, coût chez le service seulement (§3.5) | `journal.record` |
| `error.list` | `observe` | `domain` (option) | codes d'erreur et leur description, par domaine, version de la liste | aucun | — |
| `name.status` | `observe` | — | nombre de noms internés, octets, fragments | aucun | — |
| `name.get` | `observe` | `ids` (identifiants) ou `texts` (textes), l'un des deux | pour chaque identifiant, son texte ; pour chaque texte, son identifiant ou `interned: false` | aucun : ne fait **jamais** entrer un nom (PIL-4) | — |
| `profiling.status` | `observe` | — | instrumentation compilée ou non ; `mode` (`off`, `full`, `on_demand`), lu dans `t3dd_profiling::INSTRUMENTATION_MODE` (`workspace.md`, demande D3) ; profileur connecté, port, version du protocole (reçu de P0) | aucun | — |
| `engine.info` | `observe` | — | version, hôte, profil de lancement, capacités, plateforme, build (instrumenté ou non), allocateur, modules présents, graine de session ; depuis DEC-136 : rôle (`engine.role`), options du multijoueur présentes (`rollback`, `paired-tracks`, `replication`), composition (solo, en réseau, serveur) ; troisième passe : les faits publiés par la façade (`host.caller_may_wait`, `device.class`, `clock.resolution_ns`, `memory.copy_saturation_threads` s'il est mesuré) | aucun | — |
| `engine.stop` | `control` | `dry_run` | rapport d'arrêt | arrêt dans l'ordre inverse du tri | `engine.stopping`, `module.stopped` |
| `module.list` | `observe` | — | chaque module de l'annuaire : absent, éteint, allumé, **bloqué** (DEC-142) avec la capacité qui manque ; la raison va au journal avec le module et l'invocation ; `module.status` donne la capacité et la tête de son empreinte, que porte `module.blocked` (point 174) ; domaines ; `requires` ; `needs` déclarés (leur lecture par l'hôte est à `core-L6b`) | aucun ; lecture sans verrou | `module.blocked`, `module.unblocked` (un fait de `needs` apparaît ou disparaît) |
| `module.describe` | `observe` | `name` | état, cause du dernier changement, étiquettes et leur mémoire, systèmes, commandes, réglages ; troisième passe : `reloadable`, l'empreinte de chargement (`LoadFingerprint`, §3.16 point 5) | aucun | — |
| `module.list_changes` | `observe` | `name` (option), `after` | changements d'état avec leur cause (lancement de l'hôte, commande et invocation, échec, arrêt de l'hôte ; le besoin d'une scène vient avec son lot) | aucun | — |
| `module.status` (amendement 25 points 126, 133, 163, 222, 225 et 231) | `observe` | — | les générations voulue et en vigueur ; le jeu en vol (oui ou non, et sa génération) ; le dernier refus de graphes (sa génération et son code) ; le mode d'autorité attendu, avec la piste et le nombre de lots du report, ou « attendu, compilation refusée » avec le code ; pour chaque module bloqué, la capacité et la tête de son empreinte, ou « capacité inconnue » ; les comptes de `settings_missed`, de `module.host_not_lent`, de `module.service_overran` et de `module.drop_panicked` (point 249) ; la longueur de la liste d'attente des fils | aucun ; lecture sans verrou | — |
| `module.enable` | `control` | `name`, `dry_run` | modules allumés, dans l'ordre ; refus `module.blocked {capability, reason}` pour un module bloqué (seconde passe ; la raison est dans la réponse, pas dans l'événement, point 174) ; refus `command.permission_denied` pour un module à `switch_needs_admin`, essai à blanc compris (points 49 et 226) | accepté à la frontière de commandes : `prepare` en tâche de fond, puis `install` au nœud S3 du point de service qui suit (§3.7) | `module.started` |
| `module.disable` | `control` | `name`, `cascade`, `dry_run` | modules éteints, dans l'ordre ; même refus `admin` que `module.enable` (points 49 et 226) | accepté à la frontière de commandes : `stop` au nœud S3 du point de service qui suit ; après `stop`, l'hôte vide lui-même ce que le module a laissé (troisième passe, §3.16 point 5) | `module.stopped` ; troisième passe : `module.stop_left_over {module, kind, count}` (sujet, émis quand l'hôte a dû retirer quelque chose) |
| — codes et sujets (troisième passe, §3.16 point 5) | — | `error.list`, `event.subscribe` | — | — | code `module.fingerprint_mismatch {module, field}` (rendu par `check_load_fingerprint` ; le rechargeur de P7 le renvoie à qui demande un rechargement) ; sujet `module.stop_left_over {module, kind, count}` |
| — codes et sujets de l'hôte des modules (amendement 25) | — | `error.list`, `event.subscribe` | — | — | codes `module.blocked`, `module.prepare_interrupted`, `module.handle_revoked`, `module.host_not_lent`, `module.graphs_refused`, `module.graphs_failed_without_module`, `module.start_cancelled`, `module.stop_cancelled`, `module.requirement_failed`, `module.panicked`, `module.service_overran`, `module.drop_panicked` (point 249), `module.earlier_thread_alive`, `module.launch_recipe_late`, `module.offer_absent`, `module.offer_held`, `module.recipe_not_main` (point 223 (3)), `module.not_a_track_lot` (point 233), et ceux du contrat, tous dans `codes::ALL` ; sujets, avec leurs mots : `module.started` et `module.stopped` (rang, tête du nom, invocation, instant, puis le mot de la cause et du bit « inchangé », puis la tête du code ; points 150 et 224), `module.start_failed` (rang, tête du nom, invocation, tête du code), `module.stop_cancelled` (rang, tête du nom, invocation, tête de `module.stop_cancelled`), `module.blocked` (rang, tête de la capacité ; point 174), `module.unblocked` (le rang seul) |
| `project.create` | `persist` | `path`, `host`, `platform`, `modules` (option, sinon le jeu par défaut), `vcs` (seconde passe : `true` par défaut, la valeur de `project.vcs.prepare`) | manifeste écrit, liste générée ; et, si `vcs`, ce qu'a fait `project.vcs.generate` | crée un projet ; le prépare pour git (§3.15) | `project.created` |
| `project.vcs.generate` (seconde passe, DEC-145 ; DEC-145 et les études l'appelaient `project.vcs.setup`, renommé pour le verbe `generate` de la liste fermée de `commandes.md` §9.3 : il écrit les fichiers dérivés du projet pour git et la configuration locale du pilote) | `persist` (lance `git`, `commandes.md` §3.4) | `path`, `dry_run` | fichiers écrits ou changés (`.gitignore`, `.gitattributes`), entrées de configuration posées (pilote de fusion des scènes), dépôt créé ou non, Git LFS installé, absent (`project.vcs_lfs_missing`, avec la commande qui l'installe) ; rien si tout est déjà en place | prépare un projet existant comme `project.create` ; ne change que ce qui manque ; récupérable (copie des fichiers remplacés) | `project.vcs.changed` |
| `project.vcs.status` (seconde passe) | `observe` (lance `git`) | `path` | dépôt ou non, Git LFS présent ou non, pilote de fusion inscrit ou non, fichiers de `project.vcs.generate` à jour ou non, et ce qui manque | aucun | — |
| `project.module.list` | `observe` | jeu visé ; `filter` (option : pris, non pris, par défaut, conseillés) | chaque module du catalogue (`t3dd.modules.v1`) : description, pris ou non par le projet, marque `only_in`, requis par quels modules pris, pris par défaut dans un nouveau projet, hôtes et plateformes, chantier ; et, si un hôte du projet tourne, son état (`module.list`) | aucun ; c'est la liste que montre la fenêtre des modules de l'éditeur (DEC-110) | — |
| `project.module.describe` | `observe` | jeu visé, `name` | la ligne de `project.module.list`, plus `requires`, `provides`, domaines de commandes, et les conseils de `project.module.suggest` qui le concernent | aucun | — |
| `project.module.add` | `persist` | `name`, `only_in` (`all`, `test` ou `development` ; sinon la marque par défaut du module, `default-only-in`, à défaut `all` : §3.2), `dry_run` | modules ajoutés (requis compris), liste régénérée | édite le manifeste du jeu | `project.module.changed` |
| `project.module.remove` | `persist` | `name`, `cascade`, `dry_run` | modules retirés, dans l'ordre ; ce qui les nommait dans le projet | édite le manifeste du jeu ; refuse si un module pris le requiert (la réponse les nomme), ou, avec `cascade`, les retire aussi ; récupérable (copie du manifeste) | `project.module.changed` |
| `project.module.set` | `persist` | `name`, `only_in` (`all`, `test`, `development`), `dry_run` | marque appliquée, options du jeu et liste régénérées | fait passer un module pris d'une marque à l'autre (§3.2) ; refuse ce que `project.module.check` refuserait, un module requis par un module de marque plus large (la réponse les nomme) ; récupérable | `project.module.changed` |
| `project.module.suggest` | `control` (lance `cargo`, `commandes.md` §3.4) | — | modules inutiles, modules manquants, liste non régénérée, raisons (§3.10) ; à part, pour information, les modules pris par défaut dans un nouveau projet et absents de celui-ci (§3.2) | aucun | — |
| `project.module.generate` | `persist` | jeu visé | `engine_modules.rs` écrit (modules présents et annuaire) | génère | — |
| `project.module.check` | `control` (lance `cargo`, `commandes.md` §3.4) | jeu visé | écarts entre la liste et le graphe | aucun | — |
| `project.module.export_catalog` | `persist` | — | catalogue `t3dd.modules.v1` écrit | tiré des manifestes du dépôt du moteur | — |
| `project.module.check_presence` | `control` (lance `cargo`, `commandes.md` §3.4) | binaire (chemin) | marque de construction lue dans le binaire ; modules présents, absents, intrus ; textes des commandes présents ou non (`t3dd-test`) ; empreinte du graphe recalculée pour les options et la cible de la marque (§3.6, §12) | aucun | — |
| `dev.math_api.check`, `dev.math_usage.measure` | `observe` | — | signatures fautives ; pour `dev.math_usage.measure` : par crate du moteur, les éléments publics de `t3dd_math` qu'elle nomme, et les éléments publics que personne ne nomme (§3.11.4) | aucun (§3.11.4) ; fournisseur `xtask` | — |

**Écrire un fichier garde la copie précédente** (règle de `commandes.md` `1a9ad54`, §3.4.1) :
`project.create`, `project.module.add`, `project.module.remove`, `project.module.set`, `project.module.generate`,
`project.module.export_catalog` et `project.vcs.generate` écrivent par `PersistCtx::replace_file` ; `backup.list` et
`backup.restore` rendent la version d'avant. Le fichier du journal (`journal.file`) est un
ajout, pas un remplacement : il n'en relève pas.

Ce qui ne peut pas être exposé : rien. L'installation de l'allocateur global est un choix du
binaire au moment de la compilation ; elle se **lit** par `memory.info`. L'empreinte n'est
pas lisible sans crate-frontière : la commande le dit (§6.4).

### Réglages

Forme de `reglages.md` §3.3 : chaque réglage dit s'il dépend du matériel. Son défaut est
**`machine = none`** (une valeur fixe, déclarée valable sur toute machine), ou **`derived(fonction,
reads = [faits])`** (une règle, fonction pure des faits lus au démarrage ou fournis : DEC-105),
éventuellement `by_host(...)` (selon le profil de lancement). Aucun budget qui dépend de la
cadence n'est une durée : il s'écrit en fraction du pas (tour d'accord final, point 8). La
portée « moteur » est le défaut que tout réglage a ; chaque réglage nomme au moins une autre
source ; un réglage « à clé » (`<canal>`, `<nom>`) se déclare une fois pour toutes ses clés.
Ces réglages forment l'ensemble `EngineCoreSettings` que la façade déclare pour les crates de
couche 0 (§3.7) ; c'est la façade qui leur passe des valeurs ordinaires.

**Les réglages de `t3dd_command`** (proposition de l'agent qui conduit, acceptée). `t3dd_settings`
dépend de `t3dd_command` : `t3dd_command` ne peut donc pas déclarer ses réglages par le
mécanisme de `reglages.md` sans cycle. La façade (`t3dd_engine`, lot L7) les déclare — tels que
`commandes.md` §9.4 les définit : noms de leurs domaines (`command`, `job`, `event`, `session`,
`script`, `gesture`, `confirmation`, `history`, `persist`), défauts, bornes, portée, prise
d'effet — dans l'ensemble **`CommandCoreSettings`**, à côté d'`EngineCoreSettings`. Deux points
d'entrée dans `t3dd_command`, définis par `commandes.md` §4 : la structure de valeurs
ordinaires **`CommandSettingsValues`**, passée à `RegistryBuilder::new` à la construction du
registre ; et **`Registry::apply_settings`**, que la façade appelle depuis son
`settings_changed`, au nœud S3 du lot de service, avec les valeurs de la nouvelle version et
l'ensemble des champs changés (la prise d'effet `next_boundary` vaut à la frontière suivante).
`t3dd_command` ne dépend jamais de `t3dd_settings` ; `t3dd_link` et l'outil `t3dd` déclarent
les leurs eux-mêmes (`commandes.md` §9.4).

**La cadence du monde (DEC-116).** Le monde d'un nouveau jeu avance 120 fois par seconde
(défaut de `frame.md`, réglable). Aucun défaut de ce design n'est exprimé à 60 Hz, en nombre
de pas par seconde ni en durée de pas : aucun ne change. Ce qui suit le pas le suit de
lui-même : le budget d'`install`, `settings_changed` et `stop` (le nœud S3) est un quart **du
budget du lot de service** (`module.install_budget_fraction`), lui-même au plus
1/`frame.service.budget_fraction` du pas (un entier diviseur, défaut 4, `frame.md` §3.6 et §9) ;
avec ces deux défauts (0,25 du lot, un lot d'un quart du pas), c'est 1/16 du pas, soit environ 0,52 ms à 120 pas par seconde au lieu de 1,04 ms à 60 (passe de
cohérence du 2026-11-19 : « un quart du pas », 2,1 ms, était le lot entier) — `bench/demarrage` dit
si les modules de `p1-simulation` y tiennent ; un module qui atteint la part s'arrête entre deux
modules et le reste reprend au service suivant ; et les
points de service, où le journal se vide et où le conducteur lit la pression publiée, sont
deux fois plus fréquents : les anneaux du journal se vident plus souvent, rien ne grossit.
La lecture de la pression garde son propre intervalle, en millisecondes, indépendant de la
cadence.

| Réglage | Type | Défaut, et d'où il vient (`origin`) | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|-------------------------------------|--------|-------|--------|:---:|----------------------------|
| `memory.arena.initial_bytes` | entier | `derived(arena_initial_rule, reads = [memory.page_bytes])` : **4 × la page lue** (64 Kio sur la machine de mesure, 16 Kio sur des pages de 4 Kio) ; `reasoning:` l'arène grandit ensuite d'elle-même, le départ n'évite que les premières croissances ; `to_measure:` le facteur, sur `p1-simulation` (`bench/alloc-frame`, taille de régime des arènes) | 1 page à 1 Gio, arrondi à la page | octets | projet, session | `reload(resource("arenas"))` : à la création de chaque worker | — |
| `memory.arena.retention` | choix : `keep`, `high_water` | `keep`, `machine = none` ; `reasoning:` EX-6, rien ne rétrécit sans demande | — | — | projet, session | immédiat | — |
| `memory.arena.high_water_window_s` | durée | 10 s, `machine = none` (une durée de jeu, pas un budget) ; `reasoning:` assez long pour couvrir les pics d'une scène qui alterne ; `to_measure:` `bench/alloc-frame` (mémoire gardée et régularité des frames avec un `memory.trim` par seconde) | 0,1 à 3 600 | s | projet, session | immédiat | — |
| `memory.pool.default_overflow` | choix : `refuse`, `grow_and_report` | `grow_and_report`, `machine = none` ; `reasoning:` un dépassement se voit (C-2, journal) sans casser le jeu, et ne déplace rien (§6.2) | — | — | projet, session ; à clé par module | immédiat | — |
| `memory.pool.layout` (à clé par pool) | choix : `blocks`, `flat` | `blocks`, `machine = none` ; `measure:` `bench/resultats/P1/prep-memoire.json` (Q-C2, §12 : les blocs grandissent sans pic, 9,5 à 11,0 µs pour la pire insertion qui fait grandir à 1 048 576 emplacements, contre 0,44 à 3,24 ms à plat) ; `flat` : 33 à 41 % de lecture en moins pour un pool qui tient dans le cache, capacité fixée au chargement ; `flat` exige `memory.pool.default_overflow = refuse` pour son module : avec `grow_and_report` (le défaut), l'écriture est refusée par le registre et `Pool::new` refuse le pool, code `memory.pool_layout_needs_refuse` avec les deux réglages et la valeur à poser (REG-6) ; jamais corrigé en silence (REG-14) | — | — | projet ; à clé par pool | `reload(resource("<pool>"))` : à la création du pool | — |
| `memory.pool.default_block_bytes` | entier | `derived(pool_block_rule, reads = [memory.page_bytes])` : **4 × la page lue** (64 Kio ici) ; `to_measure:` le facteur — `prep-memoire` Q-C2 n'a mesuré qu'une taille de bloc, 64 Kio ; à mesurer sur `p1-simulation` par `bench/alloc-frame` (L9 : tailles de bloc de 1, 4 et 16 pages, régularité des frames et mémoire gardée) | 1 page à 16 Mio, arrondi à la page | octets | projet ; à clé par pool | `reload(resource("<pool>"))` : à la création du pool | — |
| `memory.pool.min_slots_per_block` | entier | 16, `machine = none` ; `reasoning:` en dessous, un bloc ne sert que quelques insertions et la table des blocs grandit presque aussi vite que le pool | 1 à 65 536 | emplacements | projet, session | `reload(resource("<pool>"))` | — |
| `memory.pool.max_bytes` (à clé par pool) | entier | `derived(pool_max_rule, reads = [memory.budget_bytes])` : **le budget mémoire** (amendement 8 point 3 ; égal à la mémoire permise sur un ordinateur, plafonné par la classe d'appareil ailleurs) ; `reasoning:` aucun plafond en dur ; au-delà, le processus serait de toute façon hors de ce qu'il a le droit d'utiliser | 1 bloc à 2⁴⁸ | octets | projet, session | immédiat : le propriétaire appelle `Pool::set_limits` à son `settings_changed` ; jamais en dessous des blocs vivants | — |
| `memory.trim.on_pressure` | choix : `never`, `warning`, `critical` | `warning`, `machine = none` ; `reasoning:` rendre avant l'alerte critique du système (MEM-F14) | — | — | projet, utilisateur, session | immédiat | — |
| `memory.trim.scope_on_pressure` | choix : `arenas`, `pools`, `buffers`, `all` | `all`, `machine = none` ; `reasoning:` sous pression, ce que le moteur garde au-delà de son plus haut niveau récent est ce qui coûte le moins à rendre ; aucune donnée n'est perdue, au pire une croissance plus tard | — | — | projet, session | immédiat | — |
| `memory.release.on` (selon la voie que retient le complément 2, question 11 (a), DEC-129) | choix : `never`, `trim`, `trim_and_rest` | `never`, `machine = none` ; `reasoning:` rien n'est forcé tant que le complément 2 n'a pas retenu une voie (§6.4, DEC-129) ; **à trancher par la mesure** (point C-M4 du §13) : si le coup de pouce est la voie retenue, le défaut passe à `trim`, un changement de valeur (L3 écrit la voie dès maintenant) ; `trim` : la portée `allocator` s'ajoute à chaque vidage, commandé ou déclenché par la pression (`memory.trim.on_pressure`) ; `trim_and_rest` : aussi quand la boucle passe au repos (le jeu « s'endort quand rien ne bouge », `frame.md`, DEC-108) ; refusé avec `memory.release_unavailable` si aucune voie n'est retenue | — | — | projet, session | immédiat | — |
| `memory.allocator.purge_delay_ms` (voie « délai à zéro » de la question 11 (a), DEC-129, selon le complément 2) | entier | 1 000, `machine = none` ; `reasoning:` le défaut de mimalloc 3 (`options.c`) ; 0 : purge à chaque page libérée ; **à trancher par la mesure** (point C-M4 du §13) : 0 si le délai à zéro est la voie retenue ; **posé avant le lancement** par ce qui lance le processus (variable `MIMALLOC_PURGE_DELAY`, §6.4) ; le moteur lit la valeur en marche et `memory.info` la dit | 0 à 60 000 | ms | projet | `reload(process)` : au lancement suivant | — |
| `memory.release.nudge_bytes` (voie « coup de pouce » de la question 11 (a), DEC-129, selon le complément 2) | entier | 64 Mio, `machine = none` ; `reasoning:` bien au-delà des classes de taille de mimalloc, pour que le bloc prenne et rende ses propres pages ; `to_measure:` complément 2 de `prep-memoire` | 1 Mio à 1 Gio | octets | projet, session | immédiat | — |
| `memory.release.nudge_delay_ms` (idem) | entier | `derived(nudge_delay_rule, reads = [memory.allocator.purge_delay_ms])` : **le délai de purge plus 100 ms** (1 100 ms par défaut) ; `reasoning:` la purge ne part que le délai passé ; `to_measure:` complément 2 | 0 à 60 000 | ms | projet, session | immédiat | — |
| `memory.pressure.poll_interval_ms` | entier | 1 000, `machine = none` (un délai de réaction, pas un budget de frame) ; `measure:` `bench/resultats/P1/prep-memoire.json` (Q-D2, §12) : une lecture coûte **1,66 µs** (médiane de 21 échantillons, 99e centile 2,44 µs), sous le seuil de 100 µs de la règle, donc 1 s reste ; une lecture par seconde prend 0,0002 % d'un cœur ; `reasoning:` l'intervalle de Chromium sous Windows (§6.4) ; 0 coupe le service | 0 ; 50 à 60 000 | ms | projet, session | immédiat | — |
| `memory.pressure.idle_poll_max_ms` | entier | 10 000, `machine = none` ; `reasoning:` au repos le moteur n'alloue rien, ses caches ne grossissent pas : 10 s ne retardent que le vidage de caches stables, pour 0,1 réveil par seconde (§6.4) | `poll_interval_ms` à 600 000 | ms | projet, session | immédiat | — |
| `memory.pressure.idle_backoff_factor` | nombre | 2, `machine = none` ; `reasoning:` de 1 s à 10 s en quatre lectures sans changement ; 1 garde l'intervalle constant | 1 à 16 | — | projet, session | immédiat | — |
| `memory.pressure.psi_warning_percent` (Linux) | nombre | 7, `machine = none` (une part du temps, pas une capacité) ; `reasoning:` le seuil de blocage partiel par défaut du démon qui libère la mémoire sous Android, 70 ms par seconde (§6.4) ; conçu, non mesuré | 0,1 à 100 | % | projet, session | immédiat | — |
| `memory.pressure.psi_critical_percent` (Linux) | nombre | 70, `machine = none` ; `reasoning:` son seuil de blocage complet, 700 ms par seconde (§6.4) ; conçu, non mesuré | 0,1 à 100 | % | projet, session | immédiat | — |
| `memory.pressure.available_warning_bytes` (Windows ; Linux sans PSI) | entier | `derived(pressure_warning_rule, reads = [memory.allowed_bytes])` : **le plus petit de 1 000 Mio et d'un huitième de la mémoire permise** ; `reasoning:` le seuil de Chromium sous Windows pour une grosse machine `[à vérifier]`, ramené à une part de la mémoire permise sur une petite (256 Mio sur 2 Gio) ; conçu, non mesuré | 0 à la mémoire permise | octets | projet, session | immédiat | — |
| `memory.pressure.available_critical_bytes` (idem) | entier | `derived(pressure_critical_rule, reads = [memory.allowed_bytes])` : **le plus petit de 400 Mio et d'un vingtième de la mémoire permise** ; même origine | 0 à `available_warning_bytes` | octets | projet, session | immédiat | — |
| `journal.thread_ring_records` | entier | 1 024 par worker ou thread dédié (128 Kio), `machine = none` : dépend de la charge, pas du matériel ; `to_measure:` aucune perte sur `p1-simulation` en régime établi (`bench/journal`) | 64 à 2²⁰ | enregistrements | projet, session | `reload(resource("journal.rings"))` : aux anneaux créés ensuite | — |
| `journal.other_thread_ring_records` | entier | 256 (32 Kio), `machine = none` ; `reasoning:` un thread hors de l'ordonnanceur (outil, bibliothèque) écrit rarement ; un quart d'un anneau de worker | 16 à 2²⁰ | enregistrements | projet, session | idem | — |
| `journal.min_ring_records` | entier | 64 (8 Kio), `machine = none` ; `reasoning:` l'anneau réduit, quand le budget est atteint, garde encore une rafale d'écritures entre deux vidages | 16 à `thread_ring_records` | enregistrements | projet, session | idem | — |
| `journal.rings_max_bytes` | entier | `derived(journal_budget_rule, reads = [memory.allowed_bytes, journal.rings_memory_fraction, journal.rings_derived_floor_bytes, journal.rings_derived_cap_bytes])` (amendement 24 points 2 et 36) : **0,1 % de la mémoire permise, entre 1 Mio et 256 Mio** (96 Mio sur la machine de mesure ; 4 Mio sur 4 Gio ; 1 Mio dans un conteneur de 512 Mio ; 256 Mio sur 512 Gio) ; `reasoning:` le journal ne doit jamais peser sur la mémoire de jeu | 256 Kio à 4 Gio | octets | projet, session | immédiat pour les anneaux suivants | — |
| `journal.history_records` | entier | 65 536 (8 Mio), `machine = none` : dépend de ce qu'un lecteur veut relire ; `reasoning:` à 1 000 enregistrements par seconde, plus d'une minute d'historique pour un lecteur qui interroge toutes les secondes ; `to_measure:` débit du journal en développement sur `p1-simulation` (`bench/journal`, débit en régime établi) : le défaut doit en tenir au moins 10 s | 1 024 à 2²² | enregistrements | projet, session | `reload(host)` | — |
| `journal.level.<canal>` (à clé) | choix : `trace` … `error` | `by_host(development = info, shipped = warning)`, `machine = none` ; `reasoning:` tout en développement, les seuls problèmes dans un jeu livré | — | — | projet, utilisateur, session | immédiat | — |
| `journal.file` | chemin ou vide | vide, `machine = none` ; `reasoning:` pas de fichier sans demande | — | — | projet, utilisateur, session | immédiat | — |
| `name.max_bytes` | entier | 255, `machine = none` ; `reasoning:` un nom est un identifiant, jamais un chemin ; 255 octets est la plus longue composante de nom de fichier admise par les trois systèmes, si bien qu'un nom peut toujours devenir un nom de fichier | 1 à 4 096 | octets | projet, session | `reload(host)` | — |
| `name.intern_shards` | entier | `derived(intern_shards_rule, reads = [cpu.available_total])` : **la puissance de deux au-dessus des unités de calcul permises** (16 sur la machine de mesure, 2 sur deux cœurs) ; `reasoning:` les chargeurs tournent sur les workers, un fragment par worker les fait rarement se rencontrer | 1 à 256 | fragments | projet, session | `reload(host)` | — |
| `id.session_seed` | entier de 64 bits ou vide | vide, `machine = none` ; `reasoning:` tirée de l'entropie du système au démarrage (§3.3) | 0 à 2⁶³ − 1 (bit de poids fort à 0 : identité tirée) | — | **session seulement** (ligne de commande, script rejoué) | `reload(host)` : posée au lancement, elle vaut pour ce lancement | — |
| `module.<nom>.initial_state` (à clé) | choix : `on`, `off` | `by_host` : celui que le module déclare pour chaque profil de lancement (`initial-state`) ; `link` : allumé en développement, éteint dans un jeu livré ; `machine = none` | — | — | projet, session | `reload(host)` | — |
| `module.install_budget_fraction` | nombre | 0,25 **du budget du lot de service** (lui-même 1/`frame.service.budget_fraction` du pas, défaut 4, `frame.md` §3.6 : 1/16 du pas avec les deux défauts, 0,52 ms à 120 pas par seconde), `machine = none` (une fraction, pas une durée) ; `reasoning:` le reste du lot va aux nœuds suivants, comme `frame.md` §3.6 les partage : S4 a `ecs.apply.batch_budget_fraction` du pas, borné par ce qui reste du lot, et S5 a ce qui reste ; au-delà, `install`, `settings_changed` ou `stop` sont signalés comme lents et le reste reprend au service suivant ; `to_measure:` `bench/demarrage` | 0,01 à 1 | part du lot de service | projet, session | immédiat | — |
| `module.history_records` | entier | 1 024, `machine = none` ; `reasoning:` un changement d'état n'arrive qu'à un démarrage, une commande ou une scène : 1 024 en tient bien plus qu'une session | 64 à 2²⁰ | enregistrements | projet, session | `reload(host)` | — |
| `engine.module_prepare_warn_ms` | entier | 100, `machine = none` ; **un seuil d'avertissement, pas un budget** (comme `setting.freeze_warn_ms` de `reglages.md`) : au-delà, le journal nomme le module et la durée de son `prepare` ; rien n'est arrêté ; `reasoning:` une attente plus longue que ce qu'une personne perçoit comme immédiat mérite d'être expliquée ; sur une petite machine il peut sonner, rien ne casse. Les 20 ms de `modules-et-build` Q-7 sont un critère du banc `bench/demarrage` sur la machine de mesure du moment (§2, Q-7 : sur une autre machine de mesure, sa première série publie la durée et son rapport propose son seuil), pas ce défaut | 1 à 60 000 | ms | projet, session | `reload(host)` | — |
| `memory.allocator` (seconde passe, DEC-153) | choix : `auto`, `mimalloc`, `mimalloc_v2`, `system` | `auto`, `machine = none` (une règle sur la cible, pas sur la machine) : l'allocateur du système sous iOS, iPadOS et Android, mimalloc (version 3) ailleurs ; `reasoning:` les protections matérielles de la mémoire sur téléphone (DEC-153, §6.7) ; `mimalloc_v2` (préparation de la validation, DEC-223) : la version 2, par l'option `v2` de la crate `mimalloc` ; **à trancher par la mesure** (point C-M3 du §13) : si la version 2 gagne selon la règle de DEC-129, `auto` donne `mimalloc_v2` hors des téléphones, un changement de valeur de la règle | — | — | projet, plateforme | `build` : `project.module.generate` écrit la ligne `install_engine_allocator!` de la cible | — |
| `memory.block.direct_min_bytes` (seconde passe, T-CPU-9) | entier | `derived(direct_block_rule, reads = [memory.page_bytes])` : **le plus grand de 2 Mio et de 128 pages** ; `reasoning:` au-dessus, un tampon `Pod` gagne à être rendu au système d'un coup ; en dessous, un appel au système par tampon coûterait plus que ce qu'il rend ; `to_measure:` B3 (§6.7) ; **à trancher par la mesure** (point C-M6 du §13) : la taille d'où le bloc direct gagne devient le défaut, ou `never` s'il ne gagne nulle part (préparation de la validation, DEC-223 : L3 écrit les deux dessous, le bloc direct et le `Vec`, et la valeur choisit) | 1 page à 1 Gio, arrondi à la page, ou `never` (tout `DirectBuffer` sur un `Vec`) | octets | projet, session | `reload(resource("direct_buffers"))` : aux tampons créés ensuite | — |
| `memory.prefault` (seconde passe, T-CPU-10, DEC-194) | choix : `off`, `arenas`, `arenas_and_pools` | `derived(prefault_rule, reads = [os])` : `arenas_and_pools` sur toute plateforme, tant que B2 n'a pas montré, sur celle-là, un gain dans le bruit ; `reasoning:` un défaut de page dans les premières frames est un pic ; toucher au chargement ne coûte qu'au chargement ; `to_measure:` B2 (`bench/alloc-frame`, §6.7), plateforme par plateforme (DEC-194) | — | — | projet, plateforme, session | `reload(resource("arenas"))` : à la création de chaque worker et de chaque pool | — |
| `memory.huge_pages` (seconde passe, T-CPU-7, DEC-154) | choix : `off`, `on` | `off`, `machine = none` ; `reasoning:` décision du mainteneur (DEC-154) : un réglage éteint par défaut ; refusé avec sa raison là où le système n'en a pas (§6.7) | — | — | projet, plateforme | `reload(process)` sous Windows (pages larges posées avant le lancement) ; `reload(resource("direct_buffers"))` sous Linux | — |
| `memory.budget_bytes` (troisième passe, DEC-211, DEC-215) | entier | `derived(memory_budget_rule, reads = [memory.allowed_bytes, device.class])` : **le plus petit de la mémoire permise et du plafond de la classe d'appareil** ; `reasoning:` un budget qui vaut partout, que les pools, les caches et les réserves de l'ECS lisent comme limite ; sur un ordinateur, la mémoire permise | 64 Mio à la mémoire permise | octets | projet, plateforme, session | immédiat | — |
| `memory.budget.class_cap_bytes` (troisième passe, à clé par `device.class`) | entier | `desktop`, `laptop`, `console` : aucun plafond (la mémoire permise) ; `handheld` 2 Gio, `tablet` 1 Gio, `phone` 768 Mio, `browser` 512 Mio, `machine = none` ; `reasoning:` l'étude de l'export web (§3.6) ne trouve que quelques centaines de Mo fiables sur iOS dans un navigateur, et un téléphone tue d'abord le plus gros ; `to_measure:` bancs de mémoire de P7 (téléphones) et de P8b (navigateurs), valeurs à relire | 16 Mio à la mémoire permise | octets | projet, plateforme | immédiat | — |
| `project.vcs.prepare` (seconde passe, DEC-145 ; déclaré par l'outil `t3dd`, pas par la façade) | booléen | vrai, `machine = none` ; `reasoning:` décision du mainteneur : un projet est prêt pour l'équipe d'office ; faux pour un projet qui n'utilise pas git | — | — | utilisateur, session (ligne de commande) | immédiat : au prochain `project.create` | — |
| `project.vcs.program` (idem) | chemin | `git`, `machine = none` ; `reasoning:` le programme du système, trouvé par le chemin de recherche (DEC-145) | — | — | utilisateur, session | immédiat | — |
| `project.vcs.lfs_patterns` (idem) | liste de motifs | les formats lourds courants : images (`*.png`, `*.jpg`, `*.exr`, `*.hdr`, `*.tga`, `*.psd`, `*.ktx2`, `*.dds`), sons (`*.wav`, `*.flac`, `*.ogg`), vidéos (`*.mp4`, `*.mov`), maillages et scènes binaires d'autres outils (`*.fbx`, `*.glb`, `*.blend`, `*.usdc`, `*.usdz`), `machine = none` ; `reasoning:` ce qui ne se fusionne pas ligne à ligne ; jamais un texte (DEC-145) ; un module (P4) ajoute les siens | — | — | projet | immédiat : au prochain `project.vcs.generate` | — |
| `project.vcs.ignore_patterns` (idem) | liste de motifs | `.t3dd/` (l'état local de chaque personne), `target/`, le cache de cuisson (P4), le fichier d'utilisateur des réglages et l'état local de l'éditeur (`reglages.md` §3.11), les temporaires de l'écriture sans perte (`commandes.md` §3.4.1), les caches de shaders et de pipelines (P2), `machine = none` ; `reasoning:` ce qui se recalcule ou n'appartient qu'à une personne (étude `etude-equipe.md` §3.6) | — | — | projet | immédiat : au prochain `project.vcs.generate` | — |
| `math.deterministic` | booléen | faux, `machine = none` ; `reasoning:` vitesse ; vrai : mêmes résultats d'une machine à l'autre ; **où il est exigé, ce qu'il garantit et ce qu'il ne garantit pas : §3.12** (DEC-136 le garde en option du projet) | — | — | projet | build : option `deterministic` de `t3dd_math` | — |
| `engine.role` | choix : `solo`, `local_pair`, `host`, `join`, `server`, `scripted_player` | `solo`, `machine = none` ; `reasoning:` un jeu démarre seul, le réseau s'ouvre par commande (P9) ; un rôle dont l'option ou le module manque est refusé au démarrage, avec la commande qui débloque (§3.12) | — | — | projet, plateforme, session (ligne de commande `--role`) | `reload(host)` : les pistes naissent avec le rôle | — |

Retiré à la quatrième passe : `memory.cache_line_check` (un contrôle qui ne coûte qu'une
comparaison au démarrage n'a pas à s'éteindre ; l'avertissement se tait, au besoin, par le
niveau du canal `memory`). Retirés depuis la seconde passe : `journal.max_writer_threads` (un plafond fixe d'écrivains
contredit DEC-105, §3.5), `journal.idle_drain_interval_ms` (plus de minuteur de vidage,
§3.5), `engine.module_start_budget_ms` (remplacé par la part du lot de service d'`install` et le
seuil d'avertissement de `prepare`).

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| alignement de `CacheAligned` | 128 sur `aarch64` et `x86_64` | un alignement se fixe à la compilation ; valeur imposée par le matériel, vérifiée au démarrage |
| découpage d'un handle | 32 bits d'index, 32 bits de génération | invariant de structure dont dépend la correction des pools |
| taille d'un enregistrement du journal | 128 octets | fixée par le format : 24 octets d'en-tête et 104 d'arguments (§3.5) ; multiple de toute ligne de cache connue (deux lignes de 64, une de 128) ; invariant du format binaire |
| découpage d'un `StableId` | 64 bits de session, 64 bits de rang | format d'identifiant |
| taille d'un `ContentHash` | 32 octets | sortie de BLAKE3 |
| version du format de l'annuaire des modules | `t3dd.modules.v1` | identifiant de format |
| version du format de la marque de construction | `t3dd.build_mark.v1` | identifiant de format (§3.6) |
| découpage d'un `MemoryAccount` | 16 bits | 65 536 étiquettes déclarées : format d'identifiant, bien au-delà d'une par module |
| `MAX_MARK_BYTES` (`t3dd_project`) | 64 Kio | limite du format de la marque de construction (amendement 17 point 5) |
| `APART_NAME_HASH_BYTES` (`t3dd_project`) | 8 | longueur de l'empreinte dans le nom de la copie de travail (amendement 17 point 5) |

### Dans l'éditeur

P1 précède le premier éditeur (P3b, DEC-063) : rien n'y est livré par ce design. Deux
choses y viendront, et n'appelleront que les commandes ci-dessus.

**La fenêtre des modules : exigence pour `editeur.md` (P3b), DEC-110.** Le mainteneur veut
qu'un projet choisisse ses modules dans une fenêtre de l'éditeur, qui les liste avec un
interrupteur chacun. Ce que `editeur.md` doit tenir :

| Ce que fait la fenêtre | Commande derrière (règle n°3 : aussi depuis un terminal, par MCP et par UTCP) |
|------------------------|------------------------------------------------------------------------------|
| lister les modules du moteur, avec leur description, pris ou non, pris par défaut, requis par qui, hôtes, plateformes, chantier ; filtrer | `project.module.list` (et `project.module.describe` pour le détail d'un module) |
| **l'interrupteur** : prendre un module dans le projet | `project.module.add` (requis compris ; `dry_run` pour montrer avant le clic ce qui viendra avec lui) |
| **l'interrupteur** : retirer un module du projet | `project.module.remove` (refus qui nomme les modules qui le requièrent, ou `cascade` ; `dry_run` pour montrer ce qui partira) |
| la marque `all`, `test` ou `development`, qui décide de ce qui reste en « test » et en « production » (§3.2, DEC-113) | `project.module.add {name, only_in}` à la prise, `project.module.set` ensuite |
| l'état d'un module dans l'hôte en marche : absent, éteint, allumé ; l'allumer, l'éteindre sans le retirer du projet | `module.list`, `module.describe`, `module.enable`, `module.disable` |
| les conseils : modules pris qui ne servent pas, modules qui manquent à une scène, modules par défaut absents (§3.10) | `project.module.suggest` |
| se mettre à jour quand un autre outil change les modules | sujets `project.module.changed`, `module.started`, `module.stopped` |

Derrière la fenêtre, **la liste générée par l'outil** (§3.6) : un clic édite le manifeste du
jeu et régénère `engine_modules.rs`, **sans recompiler le moteur** ; seul le jeu (et
l'éditeur du projet, construit avec les modules du projet : `modules-et-build` Q-8) se
relie. La fenêtre dit qu'un nouveau lien est nécessaire pour qu'un module pris ou retiré
prenne effet dans l'éditeur en marche ; comment l'éditeur se relie et se relance, c'est
`editeur.md` qui le conçoit. La fenêtre a nos noms et suit le style de l'éditeur web
(DEC-081). Aucune action de la fenêtre n'existe sans sa commande.

**Le panneau « mémoire »** viendra avec P3c ; il appellera `memory.*` et `journal.*`.

## 10. Stack et dépendances

Résolu le 2026-11-17 dans un projet d'essai hors du dépôt, toolchain 1.99.1, avec les
options ci-dessous ; contrôlé par `cargo-deny` 0.21.0 avec le `deny.toml` du dépôt
(`all-features = true`) : **licenses ok**, 60 paquets dans le fichier de verrouillage
(toutes cibles) avec `rtrb`, ajouté à la seconde passe. À la quatrième passe, deux projets
d'essai de plus, contrôlés de la même façon le 2026-11-17 : les lectures de la machine sous
Linux et Windows (`page_size`, `sysinfo`, `raw-cpuid` : **licenses ok**, 31 paquets) et les
candidates conditionnelles des maths et des tests (`ultraviolet`, `half`, `loom` :
**licenses ok**, 48 paquets). Après la mesure de `prep-memoire` (2026-11-18), deux dépendances
entrent, `quanta` (Q-D1) et `rustc-hash` (Q-F1) : leurs licences et celles de leur chaîne
ont été contrôlées par `cargo deny` avec le `deny.toml` du dépôt dans le projet du banc,
toutes options comprises (fiche `bench/prep-memoire/README.md`, « Candidates » : licences,
interdits et sources ok) ; `foldhash` y est déjà, par hashbrown. `brk_alloc` n'est **pas** dans
la table : c'est l'option (c) de la question 11, que le mainteneur n'a pas retenue (DEC-129) ;
elle ne reviendrait qu'avec la question, et seulement vérifiée (licences de toute la chaîne, options
de `mimalloc` qu'elle active, `cargo deny`, ancienneté) avant d'être seulement proposée (§6.4).
Le lot L0 refait de toute façon la résolution et le contrôle de toute la table en Rust 1.100
(DEC-118).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `glam` (imposée) | 0.34.3 | `default-features = false`, `std`, `f64`, `i32`, `u32` | MIT OR Apache-2.0 | aucune autre dépendance | admise ; **retenue par `prep-maths`** sous tous les calculs sauf les quatre méthodes réécrites et les séries `wide` (§3.11.2, §3.11.3, DEC-122, DEC-123) |
| `wide` (imposée) | 1.7.1 | `default-features = false`, `std` | Zlib OR Apache-2.0 OR MIT | `safe_arch`, `bytemuck` : liste blanche | admise ; **retenue par Q-M3 et DEC-123** pour les séries SoA de M1 (`f32`, `f64`), M5 `f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`), M9 et la rotation M4-rotate (`f32`, `f64`) |
| `mimalloc` (imposée) | 0.1.52 (mimalloc 3.3.2) ; **seconde passe (DEC-154)** : la version qui embarque la dernière 3.x, prise par L0 (§6.7) | `default-features = false`, `extended` | MIT | `libmimalloc-sys` (MIT, script de build : C compilé par `cc`), `cty` : liste blanche | admise ; **version 3, par le repli de la règle de Q-A2** (§12) ; la version 2 (option `v2`) reste une ligne à changer si la question 10 le demande |
| `quanta` | 0.13.0 | `default-features = false` | MIT | `libc` ; `portable-atomic` ; `raw-cpuid` (x86), `windows-sys` (Windows), `wasip1`, `wasip2`, `web-sys` (WebAssembly) : liste blanche (contrôlé dans le banc) | admise ; **retenue par Q-D1** (§3.3), revue par l'amendement 3 : source de `ThreadStopwatch`, et de `MonotonicClock` dans le navigateur seulement ; seule dépendance de `t3dd_base` ; version et options inchangées |
| `bumpalo` (imposée) | 3.20.4 | `default-features = false`, `collections`, `allocator-api2` | MIT OR Apache-2.0 | `allocator-api2` 0.2.21 | admise |
| `slotmap` | 1.1.1 | défaut | Zlib | `version_check` (script de build) | **n'entre pas dans le moteur** (question 12, DEC-129 : les deux formes du pool sont à nous, §6.2) ; seul le banc `bench/pool` (L9), hors du workspace, la lie pour comparer |
| `hashbrown` | 0.17.1 | `default-features = false`, `default-hasher`, `inline-more`, `allocator-api2`, `equivalent` | MIT OR Apache-2.0 | `foldhash` (Zlib), `equivalent` | admise |
| `foldhash` | 0.2.0 | `default-features = false` | Zlib | aucune | admise ; déjà tirée par hashbrown, nommée en direct par `t3dd_collections` pour la graine explicite de `SeededMap` (`fast::SeedableRandomState`, §3.4) : aucun paquet de plus |
| `rustc-hash` | 2.1.3 | défaut | Apache-2.0 OR MIT | aucune | admise ; **retenue par Q-F1** : le hachage de `FastMap` (§3.4) |
| `crossbeam-queue` | 0.3.14 | défaut | MIT OR Apache-2.0 | `crossbeam-utils` | admise |
| `rtrb` | 0.4.1 | défaut | MIT OR Apache-2.0 | aucune | admise ; **retenue par Q-G1** (§3.5) |
| `boxcar` | 0.2.14 | défaut | MIT | aucune | admise |
| `arrayvec` | 0.7.8 | défaut | MIT OR Apache-2.0 | aucune | admise |
| `sysctl` | 0.7.1 | défaut ; sous `cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos", target_os = "visionos"))`, les systèmes d'Apple que la crate porte (amendement 2, DEC-148 ; pas `target_vendor = "apple"`, qui prendrait aussi watchOS, où la crate ne compile pas son interface) | MIT | `libc`, `thiserror`, `bitflags`, `byteorder`, `enum-as-inner` (macro) : liste blanche | admise |
| `page_size` | 0.6.0 | défaut ; sous `cfg(any(target_os = "linux", target_os = "android", target_os = "windows"))` (amendement 2, DEC-148) | MIT/Apache-2.0 | `libc` (Unix), `winapi` (Windows) : liste blanche | admise ; conçue, non mesurée |
| `sysinfo` | 0.40.4 | `default-features = false`, `system` ; sous `cfg(any(target_os = "linux", target_os = "android", target_os = "windows"))` (amendement 2, DEC-148) | MIT | `libc`, `memchr` ; sous Windows aussi `windows` 0.62.2 et `ntapi` 0.4.3 : liste blanche | admise ; conçue, non mesurée |
| `raw-cpuid` | 11.6.0 | défaut ; seulement sur x86 et x86-64 | MIT | `bitflags` | admise ; conçue, non mesurée |
| `libm` (amendement 2) | 0.2.16 | `default-features = false` (sans l'option `arch`) ; **optionnelle**, prise par l'option `deterministic` de `t3dd_math`, qui active aussi l'option `libm` de glam (glam 0.34.3 la tire sans options : `[dependencies.libm]`, `default-features = false`, lu dans son manifeste) | MIT (contributions sous MIT ou Apache-2.0 : `LICENSE.txt`) | aucune dépendance ; un script de build qui ne fait que poser des `cfg` (`configure.rs`) | admise (MIT est dans la liste blanche) ; `cargo deny` refait par le lot qui écrit la clé |
| `ultraviolet` | 0.10.0 | `f64`, `int` | MIT OR Apache-2.0 OR Zlib | `wide` 0.7.33 (Zlib OR Apache-2.0 OR MIT), `safe_arch` 0.7.4, `bytemuck` : liste blanche | **écartée par Q-M4** (`prep-maths` : jamais plus rapide que `wide` direct, §3.11.3) ; n'entre pas dans le workspace |
| `half` | 2.7.1 | `default-features = false`, `std` | MIT OR Apache-2.0 | `cfg-if`, `zerocopy` 0.8.63 (BSD-2-Clause OR Apache-2.0 OR MIT) : liste blanche | conditionnelle : `f16`, seulement si la bibliothèque standard ne l'offre pas en stable au lot qui en a besoin (P3, P4) |
| `loom` (tests seulement) | 0.7.3 | défaut ; dépendance de développement de `t3dd_collections` | MIT | `generator`, `scoped-tls`, `tracing`, `tracing-subscriber` : liste blanche | admise ; test des ordres mémoire de `SequencedRing` (§3.4) |
| `memory-stats` | 1.2.0 | défaut | MIT OR Apache-2.0 | `libc`, `windows-sys` : liste blanche | admise |
| `getrandom` (dans `t3dd_engine` seulement) | 0.4.3 | défaut | MIT OR Apache-2.0 | `libc`, `cfg-if`, `r-efi` (licence au choix, une branche admise) | admise |
| `blake3` | 1.8.7 | `default-features = false`, `std` | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | `arrayvec`, `constant_time_eq`, `cfg-if`, `cpufeatures` (MIT OR Apache-2.0) ; `cc` au build | admise ; entre avec son premier utilisateur |
| `memmap2` (seconde passe, T-CPU-9) | 0.9.12 | défaut | MIT OR Apache-2.0 (docs.rs, lu le 2026-11-18) | `libc` (Unix) ; sous Windows, les liaisons du système que la crate tire : **à contrôler** par `cargo deny` au lot L0 | admise sous réserve du contrôle de L0 ; `DirectBuffer` seulement, `MmapMut::map_anon` et `advise` (sûres) ; jamais une projection de fichier (`unsafe`) |
| `bytemuck` (seconde passe) | celle que tire déjà `wide` | `derive` | Zlib OR Apache-2.0 OR MIT | `bytemuck_derive` (macro) : liste blanche | admise ; la vue typée d'un `DirectBuffer` (§6.7) |
| `fearless_simd` (seconde passe, T-CPU-12) | 1.0 | — | Apache-2.0 OR MIT d'après l'étude (lue sur 0.4.1 et le dépôt ; **la 1.0 n'est pas vérifiée**) | **à contrôler** dans le projet du banc | **n'entre pas dans le workspace** : banc `prep-maths` seulement (DEC-154) ; s'il gagne, son entrée se décide par amendement, licence et chaîne vérifiées |
| `allocation-counter` (tests seulement, binaire de test à part) | 0.8.1 | aucune option | MIT/Apache-2.0 | aucune | admise ; **retenue par Q-E2** : comptage par thread, juste quand 7 autres threads allouent (§12) |
| `cap` (tests seulement, option `counting`) | 0.1.2 | `stats` | MIT OR Apache-2.0 | aucune | admise ; **retenue par Q-E1** : compte juste, et enveloppe mimalloc 3 (§12) |

Écartées par la mesure de `prep-memoire` (§12) : `stats_alloc` 0.1.10 (Q-E1 : aussi juste que
`cap`, mais seulement autour de l'allocateur du système en Rust stable, alors que `cap`
enveloppe mimalloc 3) ; `bumpalo-herd`, `bump-scope`, `blink-alloc` (Q-B1 : aucune plus rapide
que bumpalo) ; `thunderdome`, `slab` (références de vitesse de la partie C, aucune question ne
les retenait) ; `slotmap` (question 12, DEC-129 : notre pool reste ; la crate ne sert qu'à la
comparaison de `bench/pool`) ; `snmalloc-rs` et `tikv-jemallocator` (références de la partie A ; snmalloc
revient à la question 10). Écartées pendant le contrôle : `libproc` 0.15.0 (MIT, aurait lu l'empreinte) lance
`bindgen` et demande la bibliothèque de Clang au build : trop lourd pour C-1, gardée pour le
banc seulement ; `tracking-allocator` (MPL-2.0, refusée par DEC-061) ; `assert_no_alloc`
(BSD-1-Clause, absente de la liste blanche) ; `ustr` (BSD-2-Clause-Patent, absente) ;
`dispatch2` (sa source d'événements est `unsafe` à appeler, §6.4) ; `win32job` 2.1.0 (MIT OR
Apache-2.0, interface sûre, mais ne sait que créer un objet de tâche, pas lire celui du
processus, §6.3) ; `windows` et `windows-sys` pour la limite d'objet de tâche et la
notification de ressource mémoire (appels `unsafe`, §6.3 et §6.4).

Aucun écart à la stack imposée : mimalloc, bumpalo, glam et wide sont retenus ; pour les
maths, `prep-maths` le confirme (§3.11.3) : glam en général, `wide` pour les séries où il gagne hors du bruit (DEC-123), et
quatre méthodes réécrites chez nous, sans dépendance (DEC-122). Pour la mémoire,
`prep-memoire` le confirme aussi (§12) : mimalloc reste (Q-A1 : l'allocateur du système est
4,6 à 6,8 fois plus lent hors du bruit de 64 octets à 1 Kio à 8 threads), en version 3 (Q-A2),
et bumpalo reste (Q-B1). Un écart ne viendrait que d'une réponse du mainteneur à la question 10
(snmalloc), chiffres à l'appui.

**La bibliothèque de maths de Trillion3D n'est pas dans cette table** (DEC-122) : ce n'est ni
une dépendance ni une source de code. Seules quatre de ses méthodes, plus rapides hors du
bruit, sont réécrites dans `t3dd_math` sous nos noms (§3.11.4, « Les méthodes réécrites ») ;
cela n'ajoute aucun paquet au fichier de verrouillage, et `cargo-deny` n'a rien à en dire. Ses
fonctions de fdlibm (`scalar::acos`, `scalar::trig`) n'entrent pas. La crate `libm`, elle,
entre sous l'option `deterministic` (amendement 2, ligne de la table ci-dessus) : c'est une
dépendance publiée par l'équipe de Rust, pas un code tiré de Trillion3D. La crate
`trillion3d-math` n'est liée que par les projets de banc hors du workspace (`prep-maths`) ;
`crate-graph` refuse toute dépendance vers elle dans le workspace (garde-fou).

**Les features de ce design (DEC-117).** `counting` (`t3dd_alloc`), `deterministic`
(`t3dd_math`), `instrumentation-on-demand` (`t3dd_profiling`, lot LT), et, dans un jeu,
`t3dd-development` et `t3dd-test` (§3.2) : **aucune n'est propre à une plateforme**, toutes
compilent sur macOS, Linux et Windows. Les dépendances limitées à un système (`sysctl`,
`page_size`, `sysinfo`, `raw-cpuid`, `libm` sous son option) le sont par une cible
(`[target.'cfg(…)'.dependencies]`) ou par l'option `deterministic`, pas par une feature propre
à une plateforme : elles n'entrent pas dans la règle. Les cibles de ces tables
(`[target.'cfg(…)'.dependencies]` de `t3dd_alloc`) sont celles de la table ci-dessus, écrites
dans le manifeste par `core-L3` ; le commentaire de la section « Foundation » du `Cargo.toml`
racine qui disait « `sysctl` on macOS ; `page_size` and `sysinfo` on Linux and Windows » suit
(amendement 2).

**La toolchain (DEC-118).** Les résolutions et les essais de ce design ont été faits avec
1.99.1. La toolchain passe à Rust 1.100 par le lot `lot/P1-toolchain-1-100`, avant tout lot
de ce design : le lot L0 refait la résolution et le contrôle `cargo-deny` des dépendances
ci-dessus avec 1.100, et corrige une version si la résolution change ; les essais compilés
(§6.1, §10) sont repris par les tests des lots L3 et L7 (le test de compilation qui doit
échouer, la déclaration de l'allocateur global sous `unsafe_code = "forbid"`), donc sous
1.100.

**Les trois critères de DEC-102, par choix.** Pour les maths, la table complète est en
§3.11.1. Pour les autres :

| Choix | Ce qu'il sait faire | Ce qui lui manque, et qui le complète | Ce que changer toucherait |
|-------|---------------------|----------------------------------------|---------------------------|
| allocateur global : mimalloc 3 | toutes tailles, libération depuis un autre thread sans verrou global, purge différée, statistiques (`stats_json`), grandes pages sur Linux et Windows | **rendre la mémoire de lui-même** : mesuré, rien en 5 s tant qu'aucune page ne se libère (§6.4) ; le forcer : son option `purge_delay` posée avant le lancement, ou un appel C (`mi_collect`) que la crate n'offre pas sans `unsafe` (question 11, §6.4) ; régler ses options à chaud : des appels C ; lire l'empreinte : rien chez lui | **une ligne** : le type que nomme `install_engine_allocator!` (et l'option `v2` pour la version 2) ; aucune autre crate ne voit l'allocateur |
| arène de tâche : bumpalo | allocation par avancée, remise à zéro qui garde le plus grand bloc, collections dans l'arène (`allocator-api2`) | partage entre threads : absent, voulu (§6.1) ; portées vérifiées : par notre emprunt de tâche | l'intérieur de `WorkerArena` et `TaskScratch` (`t3dd_alloc`) ; leurs signatures ne nomment pas bumpalo |
| pool : chez nous, par blocs et à plat (DEC-129) | notre témoin : parcours 1,2 à 7,7 fois plus rapide que `SlotMap` ; `slotmap` : lecture par handle plus rapide sur des gros objets et par handle périmé, grâce à sa génération qui dit aussi l'occupation | blocs sans déplacement et rendus par bloc : absents de `slotmap`, d'où notre pool ; ses retards de lecture face à `slotmap` se corrigent en reprenant cette idée (§6.2), vérifiés par `bench/pool` | l'intérieur de `Pool<T>` ; les handles sont les nôtres (`RawHandle`) |
| tables : hashbrown, hachage `rustc-hash` (Q-F1) ; `foldhash` à graine pour les clés venues de l'extérieur | adressage ouvert, recherche par groupes, allocateur au choix, hachage au choix | une graine contre les clés choisies pour se heurter : absente de `rustc-hash`, d'où `SeededMap` (§3.4) | les alias `FastMap`, `SeededMap` et ce qui appelle une méthode propre à hashbrown (son API est celle de la bibliothèque standard, presque à l'identique) ; changer de hachage est une ligne (`FastHash`) ; une enveloppe n'est pas retenue : les méthodes sont les mêmes que celles de la bibliothèque standard, le changement resterait local |
| file à plusieurs producteurs : `crossbeam-queue` | file bornée sans verrou, sans nœud par message | écraser le plus ancien sans boucle : absent (d'où les anneaux par thread du journal) | l'intérieur de `BoundedQueue<T>` |
| anneau à un producteur : `rtrb` | sans attente, sans verrou, sans allocation après création | — | l'intérieur de `SpscRing<T>` |
| anneau à lecteurs sans verrou : chez nous | — (aucune bibliothèque retenue) | écrit en Rust sûr (§3.4) | — |
| noms : `boxcar` | tableau en ajout seul, lecture sans verrou | l'internement : notre table fragmentée | l'intérieur de la table des noms ; `NameId` est à nous |
| petits conteneurs : `arrayvec` | capacité fixe, jamais d'allocation | — | l'intérieur de `InlineVec` |
| lecture du système : `sysctl` (systèmes d'Apple), `page_size`, `sysinfo` (Linux, Android, Windows), `raw-cpuid` (x86), `memory-stats` | clés du noyau, page, mémoire physique, disponible et limite de groupe de contrôle, ligne de cache sur x86, mémoire résidente | lecture sans allocation, empreinte, limite d'objet de tâche sous Windows, ligne de cache sous Windows sur ARM : absentes (§6.3, §6.4, §13) | les fonctions de lecture de `t3dd_alloc` (`read_machine_memory_facts`, `read_memory_allowance`, la lecture de la pression) |
| empreinte de contenu : `blake3` | empreinte de 256 bits, rapide, stable | — | l'intérieur de `ContentHash` ; **pas** la valeur des empreintes déjà écrites : un changement d'algorithme change le format (version de format) |
| allocateurs de comptage : `cap` (tout le processus, Q-E1) ; `allocation-counter` (par thread et par portée, Q-E2) | compter les allocations, globalement ou par thread | l'attribution par tâche : la sonde de l'ordonnanceur (§12) ; un coût bas à plusieurs threads (`cap` : 1,6 à 1,8 µs la paire à 8 threads, contre 6 à 78 ns pour mimalloc 3 seul : test seulement) | la macro `install_counting_allocator!` |
| chronomètre d'un fil : `quanta` (Q-D1, revue par l'amendement 3) | lecture du compteur du processeur, sans thread de fond ; retombe sur l'horloge du système sans compteur | un étalonnage au premier appel (au plus 200 ms) : fait au démarrage (§3.7) ; aucun ordre entre fils (lecture sans barrière) : d'où un type qui ne passe pas d'un fil à l'autre | l'intérieur de `ThreadStopwatch` (et de `MonotonicClock::now` dans le navigateur) ; `NanoDuration` et `Nanos` ne changent pas |

### Frontières non Rust

**Troisième passe (DEC-203, DEC-086).** La crate-frontière du rechargement du code de jeu n'est pas
inscrite dans `tools/frontieres-autorisees.txt` avant son dossier, qui ne se fait qu'après le banc
`prep-recharge-code` (P7) ; si le correctif binaire (`subsecond`) gagne, son `unsafe` reste dans la
dépendance publiée et aucune crate-frontière à nous n'est créée (T-JEU-2). Rien de cela n'entre en P1.

**Aucune crate-frontière demandée par ce design.** La mesure en a fait naître une
possible, sans la demander : forcer mimalloc à rendre la mémoire (question 11 du §13). La
recherche d'une voie sûre est faite (§6.4, DEC-083, 2026-11-18) et en a trouvé deux, sans
`unsafe` ni dépendance nouvelle : le délai de purge à zéro, posé avant le lancement, et le
« coup de pouce » ; le mainteneur les a retenues (question 11 (a), DEC-129) et elles se
mesurent (complément 2). Une crate-frontière d'une ligne (`mi_collect`) ne viendrait, dossier
DEC-083 à l'appui, que si les deux échouent et que la question revient ; `brk_alloc`, qui
l'enveloppe, n'a pas été retenue.

**Les lectures de la machine sous Linux et Windows (DEC-083).** Recherche du 2026-11-17 : pour
chaque grandeur, une bibliothèque à interface sûre ou un fichier du noyau lu par la
bibliothèque standard (§6.3). Les appels directs du système sont `unsafe` (`sysconf`,
`GetSystemInfo`, `GlobalMemoryStatusEx`, `QueryInformationJobObject`,
`CreateMemoryResourceNotification`) ; les bibliothèques retenues les enveloppent derrière une
interface sûre. Deux grandeurs restent sans lecture sûre, et le design s'en passe au lieu de
demander une crate-frontière : la limite d'un objet de tâche sous Windows (mémoire permise
prise égale à la physique, et `memory.status` le dit) et la ligne de cache sous Windows sur
ARM (constante de la cible, 128, la plus grande connue). Le premier design qui ouvrira une
crate-frontière des appels de Windows y ajoutera ces lectures, après sa propre recherche.

**L'allocateur de test (DEC-076, DEC-083).** Recherche faite le 2026-11-17 : une bibliothèque
éprouvée qui compte les allocations derrière une interface sûre.

| Piste | Source | Ce qu'elle fait | Verdict |
|-------|--------|-----------------|---------|
| `stats_alloc` 0.1.10 (MIT, 2022) | https://crates.io/crates/stats_alloc ; source lue | compte allocations, libérations, réallocations et octets, sur tous les threads ; constructeur `const` seulement autour de l'allocateur du système en stable | convient ; **écartée par Q-E1** : exacte comme `cap` (`prep-memoire` E), mais n'enveloppe pas mimalloc |
| `cap` 0.1.2 (MIT OR Apache-2.0, 2023) | https://crates.io/crates/cap ; source lue | enveloppe n'importe quel allocateur global, constructeur `const` ; avec `stats`, compte les octets alloués au total (donc toute allocation non vide) | **retenue par Q-E1** : exacte sur un travail connu (allocations et réallocations, trois relevés sur trois), enveloppe mimalloc 3 ; elle compte tout le processus, donc pas un thread seul quand d'autres allouent, comme attendu |
| `allocation-counter` 0.8.1 (MIT/Apache-2.0) | https://docs.rs/crate/allocation-counter/latest ; source lue | compte **par thread et par portée** (`measure(|| …)`, `opt_out`) ; déclare lui-même l'allocateur global du programme (autour de l'allocateur du système) | **convient pour compter par thread** : dans un binaire de test à lui seul, où l'ordonnanceur enveloppe chaque tâche de la frame dans une portée (les threads hors de la frame, comme le point d'entrée de `commandes.md`, ne sont pas comptés). Essai du 2026-11-17, `unsafe_code = "forbid"` : une allocation comptée, mille d'un autre thread ignorées ; licences contrôlées : ok. **Retenue par Q-E2** : exacte aussi quand 7 autres threads allouent sans pause (`prep-memoire` E, trois relevés sur trois) ; coût, sans seuil : 1,1 à 1,5 fois l'allocateur du système sur un thread, dans le bruit à 8 threads sauf à 16 octets (1,45 fois) |
| `assert_no_alloc` 1.1.2 | https://crates.io/crates/assert_no_alloc | interdit l'allocation dans une portée, par thread | licence BSD-1-Clause absente de la liste blanche ; par thread |
| `tracking-allocator` 0.4.0 | https://crates.io/crates/tracking-allocator | groupes d'allocation | MPL-2.0, refusée |
| `dhat` 0.3.3 | https://crates.io/crates/dhat | profilage du tas, mode test | lourd ; outil de diagnostic, pas de garde |

**Où s'écrirait le mot `unsafe`, et par qui.** Installer un allocateur global se fait par le
trait `GlobalAlloc`, que Rust marque `unsafe` à implémenter. Le mot est écrit **par la
bibliothèque** : `mimalloc` (`unsafe impl GlobalAlloc for MiMalloc`), `stats_alloc` et `cap`
(même chose pour leurs enveloppes). Notre code n'écrit qu'une déclaration :
`#[global_allocator] static …: … = …;`, dans le binaire (par `install_engine_allocator!`)
ou dans le binaire de test (par `install_counting_allocator!`). **Vérifié le 2026-11-17**
dans un projet d'essai, édition 2024, toolchain 1.99.1, `unsafe_code = "forbid"` : la
déclaration se compile pour `mimalloc::MiMalloc`, `cap::Cap<System>` et
`&stats_alloc::StatsAlloc<System>`, et le test qui attend une allocation exacte passe. La
plus petite frontière possible est donc **aucune** : le `unsafe` reste chez des
bibliothèques citées ci-dessous.

Bibliothèques retenues qui contiennent du `unsafe` :

| Bibliothèque | Ce qui la rend digne de confiance |
|--------------|-----------------------------------|
| `mimalloc` / `libmimalloc-sys` | allocateur de Microsoft, en production dans de nombreux projets ; 27 millions de téléchargements récents de la crate |
| `bumpalo` | arène la plus utilisée de l'écosystème (206 millions de téléchargements récents), testée sous Miri par ses auteurs |
| `hashbrown` | la table de la bibliothèque standard |
| `crossbeam-queue`, `crossbeam-utils` | projet crossbeam, base de la concurrence de l'écosystème |
| `boxcar`, `arrayvec`, `rtrb`, `memory-stats`, `sysctl`, `page_size`, `sysinfo`, `raw-cpuid`, `getrandom`, `blake3`, `quanta` | crates largement employées, interfaces sûres ; leur `unsafe` enveloppe des appels au système, une instruction du processeur (pour `quanta`, la lecture du registre du compteur, `src/clocks/counter.rs`) ou de la mémoire non initialisée |
| `loom` | tests seulement ; l'outil de référence de l'écosystème pour explorer les entrelacements (projet tokio) |
| `cap`, `allocation-counter` | tests seulement ; petites, lisibles en entier (lues le 2026-11-17) |

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Une feature Cargo par module sur la façade** (`t3dd_engine/sky`…) | une seule dépendance pour le jeu ; Cargo l'outille | la façade dépend alors de **tous** les modules : sa liste de dépendances optionnelles est une liste écrite à la main que chaque nouveau module modifie (le défaut `BLD-F10`, CL-11) ; un changement du jeu de features recompile la façade ; les features s'unifient entre tous les paquets construits dans une même invocation (https://doc.rust-lang.org/cargo/reference/resolver.html, « Features », lu le 2026-11-17) : un build qui prend l'éditeur et le jeu ensemble (`--workspace`) donnerait au jeu les modules de l'éditeur ; 2ᴺ combinaisons, dont la CI ne construit que deux (`--all-features` et rien) : DEC-099 serait tenue sur le papier seulement |
| **Inscription au moment de l'édition de liens** (sections distribuées, constructeurs avant `main`) | aucune liste du tout | repose sur l'éditeur de liens et sur du code exécuté avant `main` : ordre non maîtrisé (contraire à EX-4), crate liée mais non référencée retirée par l'éditeur de liens selon la plateforme, `unsafe` dans les bibliothèques de ce genre ; rien de lisible par des données (EX-12) |
| **Bibliothèques dynamiques chargées par nom** | ajout sans relier le jeu | chargement d'une bibliothèque : `unsafe` ; comportement différent entre éditeur et jeu (`BLD-F11`) ; perte de l'optimisation à l'édition de liens. Le rechargement à chaud se conçoit en P7 |
| **Tout compiler, choisir à l'exécution** | le plus simple | contraire à DEC-101 : un module non choisi serait livré |
| **Un fichier de projet séparé qui liste les modules**, en plus de Cargo | lisible par l'auteur | deux listes à tenir d'accord ; les dépendances Cargo sont déjà des données, et les commandes `project.module.*` les éditent |
| **Des phases de démarrage nommées** | éprouvées | c'est la forme qu'on dépasse (CL-10) : le graphe suffit et donne un ordre total |
| **Un allocateur de frame partagé avec verrou par arène** (`bumpalo-herd`, réserve de `bump-scope`) | durée de vie partagée toute faite | un verrou de la bibliothèque standard à chaque prise d'arène, même non disputé ; l'arène possédée par la boucle du worker et prêtée à la tâche s'en passe (§6.1, essai A). Gardées comme témoins de mesure |
| **Prêter à un worker persistant l'arène pour toute une étape** | partage des données d'une étape entre tâches | refusé par le compilateur sans `unsafe` (essai du §6.1) ; le partage passe par un `FrameBuffer`, ou par une portée si l'ordonnanceur en offre une |
| **Une seule file partagée pour le journal** | une seule structure, ordre d'arrivée direct | une opération atomique sur la même ligne de cache à chaque écriture, par 8 à 12 workers ; écraser le plus ancien y est une boucle (§3.5) ; Q-G1 mesuré **dans le bruit au sens de DEC-103** (la file disperse : écarts interquartiles de 463 et 331 ns) : la règle prend son repli, l'anneau par thread. Pour information : 99e centile d'une écriture de 21 et 46 µs à 8 et 12 écrivains, mais des écrivains ralentis qui perdent moins (§3.5) |
| **Un minuteur de vidage du journal qui s'allonge au repos** (proposé par `frame.md`) | ramène les réveils au repos de 10 à environ 2 par seconde | le réveil par l'écrivain qui remplit un anneau vide, seulement quand la boucle est au repos (« réveil armé »), en fait 0 et ne coûte qu'une lecture atomique pendant le jeu (§3.5) |
| **Un plafond fixe du nombre d'écrivains du journal** (seconde passe) | une table de taille fixe | contraire à DEC-105 : au-delà, un thread perdait tout ce qu'il écrivait ; liste en ajout seul, sans plafond (§3.5) |
| **Le filtre mémoire de `kqueue` pour être prévenu de la pression** | une interface sûre (`nix`), aucun réveil | essayé : refusé par le noyau pour un programme ordinaire (§6.4) |
| **Arrêt dans l'ordre inverse des fins de démarrage** (première passe) | un module s'arrête après ceux qui ont fini avant lui | dépend de l'horloge dès que des modules démarrent en parallèle : pas reproductible (EX-4, CL-10) ; remplacé par l'inverse du tri (§3.7) |
| **Un pool à plat par défaut** | une indirection de moins à la lecture : mesuré, 33 à 41 % de lecture en moins quand le pool tient dans le cache (Q-C2) | grandir déplace tous les objets au milieu d'une frame (D15) : mesuré, jusqu'à 3,24 ms pour une insertion à 1 048 576 emplacements de 256 octets ; rien ne se rend par bloc. **Gardé comme choix par pool**, capacité fixée au chargement (§6.2, `memory.pool.layout`) |
| **mimalloc 2 par défaut** | 5 fois plus rapide que la 3 à 1 Kio à 8 threads, hors du bruit (Q-A2) | pas encore : A2 est dans le bruit partout sur la machine chargée, et la 3 est 19 à 25 % plus rapide sur les petits blocs à 1 et 4 threads ; le mainteneur garde la 3 et fait remesurer au calme (question 10 (a), DEC-129) ; la 2 la remplacera si elle gagne au-delà du bruit en moyenne sur cette mesure (règle de combinaison, §12, lue avec DEC-130 : plus de seuil de 10 %) |
| **snmalloc comme allocateur global** | rend la mémoire dès la libération, aussi rapide que mimalloc 3 sur les petits blocs et 6 fois plus à 1 Kio à 8 threads (A1, A5) | 2,3 à 2,8 fois plus lent que mimalloc 3 sur les grands tampons qui croissent jusqu'à 64 Mio (A3, hors du bruit) : rendre à chaque libération se paie à chaque nouvelle demande ; hors de la stack imposée ; bibliothèque C++ construite par `cmake`, dont le temps de build (C-1) n'est pas mesuré. Proposé au mainteneur, question 10 (c), sans recommandation |
| **L'horloge de la bibliothèque standard pour tout** (`std::time::Instant`) | aucune dépendance dans `t3dd_base` | 13,4 fois plus chère que `quanta` par lecture, hors du bruit (Q-D1) : une durée mesurée sur un même fil n'a pas besoin de l'ordre entre fils et la paierait pour rien. **Amendement 3 : retenue pour `MonotonicClock`**, l'horloge des instants comparés entre fils |
| **`quanta` pour tout** (première réponse de Q-D1, amendement 3) | une seule horloge, la plus rapide | recule entre fils : 61 760 et 64 825 lectures sur deux essais de 8 fils × 100 000, plus petites qu'une lecture publiée avant elles, jusqu'à 959 ns (DEC-228) ; un journal ou des événements datés ainsi se trient dans le mauvais ordre |
| **Une seule horloge à deux lectures** (`now` exacte, `now_fast` rapide, rendant toutes deux un `Nanos`) (amendement 3) | un seul type | rien n'empêche de comparer une lecture rapide d'un fil à celle d'un autre : la faute ne se voit qu'à l'exécution, rarement ; deux types, dont l'un ne passe pas d'un fil à l'autre et ne rend que des durées, la refusent à la compilation |
| **Un chronomètre qui rend des instants marqués de leur fil** (amendement 3) | des instants rapides, plus souples qu'une durée | chaque comparaison vérifie le fil à l'exécution, donc coûte et peut échouer ; le type non `Send` qui ne rend que des durées dit la même règle sans rien vérifier en marche |
| **Le journal daté au chronomètre rapide, puis recalé ou trié** (amendement 3) | 1,3 ns au lieu de 17 ns par écriture retenue | recaler chaque fil sur l'horloge du système à intervalle ne corrige pas un recul de quelques centaines de nanosecondes entre deux écritures proches ; l'ordre reste faux là où il compte (§3.5) |
| **`foldhash` pour toutes les tables** | le défaut de hashbrown, aucune dépendance de plus | plus lent que `rustc-hash` hors du bruit sur 5 des 8 recherches mesurées, jamais plus rapide (Q-F1) ; gardé là où sa graine sert (`SeededMap`, §3.4) |
| **`rustc-hash` pour toutes les tables** | une seule table, la plus rapide | sans graine : des clés venues de l'extérieur (requêtes, fichiers) peuvent être choisies pour se heurter ; `SeededMap` les protège, dans la limite que `foldhash` dit lui-même, et SipHash face au réseau (§3.4) |
| **Inscrire chaque conteneur gardé comme cible de vidage partagée** (première passe) | un vidage central | un conteneur possédé par un module n'est pas `'static` : il faudrait un verrou ou un compteur de références ; l'étape `trim` passe par son propriétaire (§6.4) |
| **Une pile à marques** | familière | la libération dépend de l'ordre des marques ; en Rust, l'emprunt l'exprime mieux |
| **Comptage de références par bloc pour les données de frame** | durées qui se chevauchent entre threads | un atomique par allocation et par libération ; l'emplacement de frame (`FrameBuffer`) couvre le chevauchement entre étages sans compteur |
| **Suivi par étiquette dans l'allocateur global** | attribue chaque allocation | `unsafe` à nous (enveloppe de `GlobalAlloc`) et coût sur chaque allocation : le défaut `MEM-F5` ; inutile quand le chemin chaud n'alloue pas (§6.5) |
| **Réexporter les types de glam** (première passe de ce design) | le build le plus court, l'API complète de glam | un changement de bibliothèque toucherait tout appel d'une méthode dans tout le moteur : contraire à DEC-102 (« ne pas être limité par un mauvais choix ») ; remplacée par nos types enveloppes (§3.11.4) |
| **Recopier toute l'API de glam dans nos enveloppes** | aucune méthode ne manquerait | des centaines de méthodes jamais appelées, du temps de build pour rien ; l'API grandit à la demande |
| **Une crate-frontière dédiée à l'allocateur de test** (DEC-076) | prévue par le brief | deux bibliothèques éprouvées le font sans `unsafe` de notre côté (§10) |
| **Source d'événements du système pour la pression** (`dispatch2`) | réaction immédiate | constructeur `unsafe` dans la version 0.3.1, gestionnaire sur un thread du système hors de l'ordonnanceur ; la lecture périodique, une fois par seconde, suffit à réagir avant l'alerte critique |
| **Forcer mimalloc à rendre (`mi_collect`) par une crate-frontière à nous** | rendre tout de suite | sa nécessité est **établie** par la mesure (Q-A3 : 0 % rendu en 5 s, §12) ; mais deux voies sans `unsafe` restent à mesurer (délai de purge à zéro, coup de pouce, §6.4) : DEC-083 les fait passer d'abord ; le mainteneur a retenu cet ordre (question 11 (a), DEC-129) : la crate-frontière n'est que l'option (b), si la question revient, pas une demande de ce design |
| **Prendre `brk_alloc` pour appeler `mi_collect`** (proposé à la première passe de cette mesure) | une fonction sûre, aucun `unsafe` chez nous | non vérifiée : licence lue sur docs.rs seulement, chaîne et options de `mimalloc` non contrôlées, `cargo deny` non passé ; publiée le 2026-10-30, petite, liée à un autre projet : pas une bibliothèque éprouvée au sens de la règle 07 ; option (c) de la question 11, non retenue (DEC-129) |
| **Rendre la mémoire « fermement »** (crate-frontière qui appellerait le système au lieu de « réutilisable ») | le résident baisserait aussi | lecture de l'architecte sur la mesure de snmalloc, à confirmer par Q-A3 bis (Q-A4, `Q-6`) : ce que « réutilisable » retire de l'empreinte, macOS l'a compté reprenable en entier (1 020 Mio sur 1 020 avec snmalloc, même appel du système) ; rendre « fermement » ne gagnerait rien |
| **`tracing` comme journal du moteur** | standard de l'écosystème | formatage et allocations chez les abonnés courants, génériques lourds à la compilation ; un raccord froid suffit pour les bibliothèques tierces |
| **Noms internés insensibles à la casse, en double table** | comme chez Unreal | double mémoire et double recherche (`core-memoire-conteneurs.md` §12) ; normaliser à la surface suffit |
| **Publier la bibliothèque de maths de Trillion3D sous une licence permissive et la prendre en dépendance** (conseil de la quatrième passe, question 1 du §13) | une version fixée, une seule crate qui en dépend | ni dépendance ni code repris (DEC-122) : seules quatre méthodes plus rapides hors du bruit sont réécrites sous nos noms (§3.11.4) |
| **Verser dans `t3dd_math` le code de la bibliothèque de maths de Trillion3D qui gagne ou qui seul égale le web** (DEC-109, sixième passe) | identité au bit près avec le web dans le cœur ; code déjà écrit | remplacé par DEC-122 : la performance avant tout ; l'égalité avec le web se traite à l'export ; du code repris aurait demandé une étude et une relecture emprunt par emprunt, et aurait fait entrer des fonctions d'origine Sun (fdlibm) |
| **Une voie exacte (`exact`) dans le cœur, tenue par un test de valeurs de référence du web** (cinquième et sixième passes) | un cook et un export identiques au web par construction | DEC-122 : pas un critère du cœur ; le cœur prend la forme la plus rapide, l'export (`export-web.md`, P8b) convertit et vérifie |
| **Une seule option `t3dd-development` pour tout ce qui ne va pas dans le jeu livré** (quatrième passe) | une marque à deux valeurs, plus simple | ne distingue pas les deux sorties « test » et « production » de DEC-113 : le pilotage (`link`) doit rester dans un jeu de test et partir d'un jeu de production ; d'où la marque `test` et l'option `t3dd-test` (§3.2) |
| **Une option du jeu par module marqué** (`t3dd-dev-<module>`, envisagée à la cinquième passe) | ajuster chaque préparation module par module | écartée : le mainteneur a retenu la lecture des architectes de « ajuster module par module » (DEC-113 ; DEC-224, question 17 (a), §3.2). La marque, changée par `project.module.set` ou dans la fenêtre des modules, ajuste déjà module par module, et une option par module multiplie les combinaisons à construire et à prouver (DEC-099) (`commandes.md` §3.2.3) |
| **Promettre des temps de compilation avant la mesure** (conseil de la quatrième passe, question 5 du §13) | un objectif écrit dès le design | sans mesure sur du vrai code, un chiffre n'est qu'une supposition ; le mainteneur veut le plus rapide possible, avec des seuils fixés au rapport de P1 après la première mesure (DEC-111) |
| **Laisser la lumière indirecte hors du jeu de modules par défaut** (conseil de la quatrième passe, question 6 du §13) | le module le plus coûteux pour la carte graphique | le mainteneur la prend par défaut (DEC-112) : l'image est plus belle sans réglage ; l'auteur la retire d'une commande ou d'un clic s'il n'en veut pas |
| **Une cadence en nombre flottant** (`f64` hertz) (seconde passe) | une seule valeur, lisible | 29,97 n'est pas 30000/1001 en binaire ; une somme d'intervalles flottants dérive ; deux cadences égales peuvent ne pas se comparer égales ; la fraction entière, réduite, est exacte et coûte une multiplication et une division en 128 bits (§3.13) |
| **Lire `29.97` comme 30000/1001** (seconde passe) | ce que tape un monteur | une correction silencieuse (REG-14) : 29,97 peut aussi vouloir dire 2997/100 ; le refus donne la forme exacte en indice, une fois |
| **Une bibliothèque de code temporel** (`libltc`) | décodage du code audio déjà écrit | LGPL, refusée (DEC-061) ; la règle des images sautées tient en quelques lignes (§3.13) |
| **Mettre les pools dans des blocs directs du système** (seconde passe) | ils rendraient leur mémoire au moment voulu | il faudrait implémenter le trait d'allocateur, marqué `unsafe` par Rust, ou réinterpréter des octets en objets quelconques ; `DirectBuffer` se limite aux types `Pod`, sans `unsafe` (§6.7) |
| **mimalloc partout, téléphones compris** (conseil de l'étude, option a) | un seul allocateur, mesurable avant de choisir | le mainteneur a choisi la protection matérielle d'abord (DEC-153) |
| **Grandes pages allumées par défaut sous Linux** (option c de l'étude) | un gain possible sur les gros tas | non mesuré, et une mémoire résidente plus grosse ; DEC-154 : éteintes par défaut (§6.7) |
| **Les noms de modules de l'étude, en français** (`pnj`, `foule`, `pnj-langage`) (seconde passe) | ceux de l'étude | un nom de module est un identifiant du code et un domaine de commandes : en anglais (`07-conventions-rust.md`) ; la correspondance est dans la table du §3.2 |
| **Les conversions de couleur dans `t3dd_base`** (seconde passe) | l'étiquette et le calcul ensemble | `t3dd_base` n'a pas de maths (DEC-072) : l'étiquette ici, les calculs dans `t3dd_math` (P3c) |
| **git par une bibliothèque liée** (`git2`, qui lie libgit2 ; `gix`) (seconde passe) | aucun programme externe à trouver | libgit2 est sous GPL avec exception de liaison, hors de la liste blanche (DEC-061) ; `gix` est admis par sa licence mais lourd pour le temps de build, pour quatre appels ; le programme du système est ce que DEC-145 retient, derrière une interface qui admettra d'autres fournisseurs |
| **Une crate de dessin de débogage dès P1** (seconde passe) | la place et le code ensemble | rien ne dessine en P1 (pas de rendu) ; la place, la règle de coût nul et la preuve d'absence sont posées ici, la crate naît avec son premier dessin (P3b, §3.15) |
| **Des textes statiques par numéro, dans une table inscrite au `declare`** (amendement 2) | une place par texte au lieu d'une copie | le `declare` ne voit pas les endroits du code où la macro crée un site ou un message ; une inscription à l'édition de liens dépend de l'éditeur de chaque plateforme (ligne plus haut) ; un texte quelconque `&'static str` n'a pas de numéro sans une table de recherche par adresse sur le chemin de l'écrivain. Retenu : le texte est copié (quelques octets), le site prend son rang chez le service, seul écrivain de l'historique |
| **Les étiquettes de type prises dans le gabarit ou le site, 13 valeurs au lieu de 12** (amendement 2) | une place de plus | il faudrait déduire à la compilation le type de chaque argument de la macro, dans un `static`, et un texte de longueur variable demande encore sa longueur ; un enregistrement qui se lit sans son site est plus sûr à relire (fichier du journal, rejeu) ; le coût est un mot écrit par enregistrement |
| **Les clés des détails rangées dans l'erreur** (couples clé, valeur ; amendement 2) | des détails sans lien avec le texte | 16 octets par clé : l'erreur dépasse le seuil de 128 octets du lint `clippy::result_large_err` ; les noms du gabarit sont déjà ces clés, et les retrouver dans le texte aide qui le lit |
| **Un chemin de champ en rangs fixes de 32 bits** (`[u32; 8]`, amendement 2) | le plus simple à lire | 8 pas pour 33 octets, quand l'écriture à longueur variable en donne jusqu'à 31 dans 32 octets, et au moins 6 de toute taille ; décoder un rang coûte quelques instructions, hors de la frame |
| **Le nom des courbes dans `t3dd_math`** (amendement 2) | le nom et le calcul ensemble | `t3dd_base` porte la courbe d'un `ColorSpace` et ne peut pas dépendre des maths ; deux énumérations aux mêmes valeurs seraient à tenir d'accord |
| **Nos propres fonctions transcendantes sous `deterministic`** (sin, cos, exp, ln, atan, asin, acos, atan2, tan, pow, écrites par `core-L2` ; amendement 2) | aucune dépendance de plus ; écrites et à 1 à 3 ulp | moins précises que `libm` (seuil de 1 ulp retenu, §3.12) ; une surface de calcul à prouver et à tenir seuls, pour chaque domaine et chaque argument extrême ; leur origine (formes et coefficients) devrait être établie pour écarter tout emprunt à fdlibm par Trillion3D (DEC-122) ; `libm` est petite, sans dépendance, sous MIT, tenue par l'équipe de Rust, et glam sait déjà la prendre. Leur vitesse face à `libm`, sous l'option, n'est pas mesurée : `bench/maths-enveloppe` (L9) mesure `libm` face aux fonctions du système, et une forme plus rapide au-delà du bruit, à précision égale, reviendrait par amendement (DEC-130) |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| `C-2`, garde globale | allocateur de comptage de tout le processus (`cap` autour de mimalloc 3, retenu par Q-E1) installé dans le binaire de test (`counting`), fenêtre ouverte du début à la fin d'une frame de `p1-simulation` après échauffement (`AllocationWindow`), services de fond coupés par réglage pour ce test seulement | test bloquant dans le workspace : `examples/p1-simulation/tests/alloc_frame.rs` (L7), passé par `tools/check.sh` ; banc `bench/alloc-frame` (L9) pour la publication | 0 allocation |
| `C-2`, par thread | binaire de test à part avec `allocation-counter` : l'ordonnanceur enveloppe chaque tâche de la frame dans une portée de comptage (sonde du mode de test) ; les threads hors de la frame (point d'entrée de `commandes.md`, services) ne sont pas comptés. Il nomme la tâche fautive et sert le test `boundary_allocates_nothing` de `commandes.md` | test bloquant : `examples/p1-simulation/tests/alloc_per_task.rs` (L7) | 0 allocation par tâche de la frame |
| allocations des services, rien de caché | services **allumés** (pression, vidage du journal, minuteurs), 60 s de `p1-simulation` : allocations par seconde hors du graphe de frame, **par service** (la file de service, en mode diagnostic sur un seul thread, relève le compteur avant et après chaque tâche de service) et **par thread** (nom du thread de service sur lequel elles tombent) | `bench/alloc-frame`, publié à chaque rapport | publié ; aucune n'est sur un worker du graphe de frame |
| coût nul des compteurs | le même test compte les opérations sur les compteurs d'étiquette pendant la frame | test | 0 |
| journal sans allocation | 10⁶ écritures depuis autant de threads que la machine a de cœurs (12 sur la machine de mesure) dans la fenêtre | test | 0 allocation, aucune perte sous la capacité |
| journal sans dispute | ns par écriture retenue et par écriture écartée, de 1 écrivain au nombre de cœurs de la machine (1, 4, 8 et 12 sur la machine de mesure) | banc annoncé `bench/journal` | écriture écartée : une lecture et un branchement (sous 2 ns) ; écriture retenue : pas de dégradation de 1 à 12 écrivains au-delà du bruit |
| journal sans plafond d'écrivains | 300 threads qui écrivent chacun une fois, budget des anneaux réduit | test | chaque thread a un anneau ou un anneau réduit signalé ; aucune perte silencieuse ; un trou signalé pour chaque perte |
| réveils au repos (DEC-105, C-5) | `p1-simulation` endormie 60 s, `link` éteint : réveils du processus attribués à ce socle | `bench/scene-immobile-cpu` (`frame.md`) | journal 0 ; pression ≤ 0,1 par seconde |
| règles du matériel | les règles `derived` de §9 évaluées sur des faits fournis (`setting.facts_override`, `reglages.md`) : 1 cœur, pages de 4 Kio, 2 Gio ; 256 cœurs, 512 Gio ; une ligne de cache de 256 octets ; un conteneur étroit (hôte de 256 Gio, 512 Mio permis), puis sa limite portée à 2 Gio en marche (`setting.fact.simulate`) | test | valeurs attendues ; avertissement pour la ligne de 256 ; dans le conteneur, toute règle « par Gio » donne la valeur des 512 Mio, puis celle des 2 Gio pour ce qui est créé ensuite |
| lectures de la machine sous Linux et Windows | lecture des faits (`read_machine_memory_facts`, `read_memory_allowance`) et de la pression sur les machines de la CI ; analyse des fichiers PSI et des limites de groupe de contrôle sur des textes d'exemple | test, sur la CI des trois systèmes (conçu, non mesuré) | chaque fait lu ou pris par défaut avec sa raison ; niveaux attendus sur les textes d'exemple |
| pression simulée, un seul moyen | `memory.pressure.simulate warning`, puis `setting.fact.list` (la valeur du fait `memory.pressure` et sa marque « simulé »), puis `setting.fact.simulate` sur `memory.pressure` à `critical`, puis `memory.pressure.get` | test | les deux commandes voient la même valeur ; une seule valeur simulée ; `setting.fact.clear` rend la lecture réelle |
| ordres mémoire de `SequencedRing` | un écrivain et deux lecteurs sur un anneau de deux emplacements, sous `loom` ; puis lecteurs concurrents sur la machine (aarch64) et sur la CI (x86-64) | test | aucun enregistrement lu à moitié écrit dans aucun entrelacement exploré |
| taille de l'erreur (amendement 2) | `size_of::<EngineError>()`, `size_of::<ErrorMessage>()`, `size_of::<FieldPath>()` sur chaque cible de la CI | test `engine_error_fits_under_the_large_error_threshold` (L1) | au plus 120, 64 et 32 octets |
| arguments encodés (amendement 2) | chaque étiquette écrite puis relue, dans les deux capacités ; texte de 95 et 47 octets puis d'un octet de plus, et un caractère de plusieurs octets à la limite ; conversion en mots et retour | tests `encoded_args_roundtrip_every_kind`, `text_arg_cut_at_char_boundary` (L1) | valeurs égales ; texte coupé sur un caractère entier et marqué tronqué ; jamais d'allocation |
| noms d'un gabarit (amendement 2) | `message!` avec un nom absent du texte, et un texte avec une marque sans valeur | test de compilation qui doit échouer (L1) | refusé à la compilation |
| chemin de champ (amendement 2) | 6 rangs de `u32::MAX`, 31 rangs sous 128, puis un de plus ; égalité de deux chemins égaux construits différemment ; forme en rangs | test `field_path_capacity_and_text` (L1) | `push` refuse au-delà ; égalité et hachage justes ; `#2/0/5` |
| historique du journal sans référence (amendement 2) | des sites vus pour la première fois par le service pendant que des lecteurs lisent l'historique ; relecture de chaque enregistrement par son rang | test `journal_history_resolves_site_by_rank` (L5) | chaque enregistrement relu nomme son site ; aucun « site inconnu » |
| projection (amendement 2) | `(0, 0, -near)`, un point lointain sur l'axe, `+x` et `+y` | test `projection_convention_holds` (L2) | profondeur 1, tend vers 0, haut et droite gardés |
| fonctions transcendantes sous `deterministic` (amendement 2) | écart le plus grand en ulp contre une référence `f64` arrondie, par fonction, sur les entrées figées et un balayage de chaque domaine | test `deterministic_transcendentals_error_published` (L2) | publié par fonction ; 1 ulp pour les fonctions `f32` |
| horloge des instants entre fils (amendement 3, DEC-228) | 8 fils × 100 000 lectures de `MonotonicClock::now` ; chaque fil compare sa lecture à la précédente du même fil et à la plus grande lecture publiée par un autre fil avant elle (publication `fetch_max` en `AcqRel`, lecture en `Acquire`), en `debug` et en `release` | test `monotonic_clock_never_goes_back_across_threads` (L1), joué par la CI des trois systèmes | aucun recul, ni sur un fil ni face à une lecture publiée par un autre |
| chronomètre d'un fil (amendement 3) | sur chacun de 8 fils, un `ThreadStopwatch` lancé sur ce fil, puis 100 000 `elapsed` et `lap` alternés | test `thread_stopwatch_never_goes_back_on_one_thread` (L1) | chaque `elapsed` au moins égal au précédent depuis le même départ ; aucune durée négative (saturée à zéro, jamais atteinte) ; la somme des `lap` égale au plus l'`elapsed` d'un témoin lancé avant |
| chronomètre qui ne quitte pas son fil (amendement 3) | un `ThreadStopwatch` déplacé dans `std::thread::spawn`, puis partagé par référence dans `std::thread::scope` | deux tests de compilation qui doivent échouer (doc `compile_fail`, L1) | refusés : ni `Send` ni `Sync` |
| ordre du journal entre fils (amendement 3) | 8 paires de fils ; dans chaque paire, le premier écrit un enregistrement puis publie un drapeau (`Release`), le second attend le drapeau (`Acquire`) puis écrit le sien ; 10⁵ tours, anneaux vidés par le service | test `journal_merge_keeps_cross_thread_order` (L5), en `release` aussi | l'instant du second n'est jamais plus petit que celui du premier ; dans l'historique, le second ne précède le premier que si leurs instants sont égaux (deux lectures dans le même pas de l'horloge, `clock.resolution_ns`, lue sur la machine : par exemple 41,7 ns pour un compteur à 24 MHz) |
| horloge du journal (amendement 3) | `set_clock` avant toute écriture, puis après une écriture | test `journal_clock_set_once` (L5) | accepté avant ; refusé après (`journal.clock_already_set`), origine inchangée |
| `MEM-F6` à la compilation | une référence d'une arène de tâche qui survit à la tâche | test de compilation qui doit échouer (essai du §6.1, E0521) | refusé |
| vidage des caches | allouer, libérer, `memory.trim`, puis `memory.status` ; l'empreinte du processus lue avant et après par `/usr/bin/footprint` (macOS, comme `prep-memoire` A5 : le résident ne montre pas ce qui est rendu en « réutilisable », §6.4) | test | le `TrimReport` égale ce que les propriétaires ont rendu à l'allocateur global ; ce que l'empreinte perd ensuite dépend de la réponse à la question 11 (aujourd'hui, mesuré : rien en 5 s) et devient un seuil de ce test quand elle est donnée |
| pression | `memory.pressure.simulate warning` | test | étape `trim` de chaque module en marche appelée ; arènes ramenées à leur plus haut niveau ; événement émis |
| module éteint (DEC-101) | `module.disable` d'un module témoin, puis `memory.tag.list`, liste des systèmes | test | ses étiquettes à zéro, aucun système ordonnancé |
| module non choisi (DEC-101) : **preuve première** | `p1-simulation` construit avec et sans un module, et dans les trois sorties (développement : `t3dd-development` ; « test » : `t3dd-test` seule ; « production » : aucune des deux, §3.2, DEC-113) ; `project.module.check_presence` lit dans **chaque binaire construit** sa marque de construction (§3.6 : modules, options, cible, empreinte du graphe), puis recalcule le graphe résolu par `cargo metadata` pour ces options (`--features`, `--no-default-features`) et cette cible (`--filter-platform`) — `cargo metadata` ne prend pas de profil, et n'en a pas besoin : un profil ne choisit aucune dépendance (§3.2). Une crate absente de ce graphe n'est pas compilée pour ce build, donc pas dans l'exécutable | contrôle de `tools/check.sh` (lot LT) | marque présente et empreinte égale ; le module non choisi est absent de la marque et du graphe ; chaque module choisi est présent ; un module marqué `test` est absent de la sortie « production », un module marqué `development` des sorties « test » et « production » ; textes des commandes présents avec `t3dd-test`, absents sans ; un binaire dont la marque ne correspond pas est refusé |
| module non choisi : **contrôle second** | la table des symboles du binaire en profil `profiling` (mêmes optimisations que `release`, symboles gardés) | même contrôle | ce qu'il ajoute : il confirme que le code d'un module **choisi** est bien là et attribue la taille par crate ; il ne prouve jamais une absence (l'édition de liens peut vider les symboles d'un module présent) |
| poids d'un module ; poids de l'annuaire | taille de l'exécutable `release` de `p1-simulation` avec et sans le module ; taille des données de l'annuaire | relevé du rapport de P1 ; la mesure officielle est en P7 (`bench/build-application`) | publié, pas de seuil |
| ordre de démarrage | modules témoins avec `requires` ; ordre relevé sur 100 lancements, avec des `prepare` de durées tirées au hasard ; démarrage qui échoue au milieu | test | même ordre à chaque lancement : rang puis nom ; arrêt dans l'ordre inverse du tri ; mêmes registres et même monde quel que soit l'ordre des fins de `prepare` ; échec : arrêt de ceux déjà démarrés |
| budget de démarrage (`modules-et-build` Q-7) | durée des étapes `declare`, `prepare` et `install` sur `p1-simulation` ; durée de chaque `install` face à sa fraction de pas | banc annoncé `bench/demarrage` (une ligne JSON de l'exemple suffit en P1) | **sur la machine de mesure seulement** : 20 ms proposés ; ailleurs, publié sans seuil (la durée dépend de la machine, DEC-105) |
| pool face à `slotmap` (Q-C1, DEC-129) | nos deux formes de `Pool<T>` face à `SlotMap` et `DenseSlotMap`, opérations de la partie C de `prep-memoire` (insérer, lire par handle valide et périmé, retirer, parcourir, réinsérer ; 16, 64 et 256 octets ; 1 024, 65 536 et 1 048 576 emplacements) | `bench/pool` (L9) | aucune opération plus lente que `slotmap` au-delà du bruit (DEC-130) ; l'avance au parcours publiée |
| enveloppes des maths sans coût | les boucles M1 à M11 avec nos types et avec glam directement ; code machine de fonctions témoins | banc annoncé `bench/maths-enveloppe` ; test | dans le bruit ; même nombre d'instructions |
| méthodes réécrites pour la vitesse (Q-M1, DEC-122) | M4-rotate (`f32`, `f64`), M6, M7 et M8 en `f32` : notre fonction, sur nos types, face à glam directement et face à la forme que `prep-maths` a mesurée ; M6 avec sa branche de l'inverse infini (§3.11.3, « Ce que la mesure ne tranche pas proprement », point 1) | `bench/maths-enveloppe` (L9) | chaque méthode réécrite n'est gardée que si ce banc la mesure **plus rapide que glam hors du bruit** (DEC-103) ; sinon, glam (DEC-122, « sinon, glam ») : la règle de Q-M1, pas un seuil nouveau |
| EX-10 | `dev.build_time.measure` : froid, incrémental (`t3dd_engine`), socle (`t3dd_base`, dépendants permis), sans changement ; plus une charge qui relie `p1-simulation` ; toolchain 1.100 (DEC-118) | outillage de P0, rapport de P1 | **aucun seuil promis avant la mesure** (DEC-111) : objectif, le plus rapide possible ; C-1 (5 s en incrémental) reste le critère du brief ; les autres seuils (socle, sans changement, froid) sont proposés au mainteneur par le rapport de P1, après la première mesure sur du vrai code |
| maths | banc préparatoire, **mesuré** : `bench/resultats/P1/prep-maths.json`, commit `0d8b7af`, toolchain 1.99.1, 2026-11-17 ; rotation `wide` (DEC-123) : `bench/resultats/P1/prep-maths-rotation.json`, commit `7cc865a`, Rust 1.100.0 | `bench/prep-maths` | règles de §3.11 ; réponses de Q-M1 à Q-M6 en §3.11.3 |
| mémoire | banc préparatoire, **mesuré** : `bench/resultats/P1/prep-memoire.json`, commit `4979a19`, Rust 1.100.0, 2026-11-18, **machine pas au repos** | `bench/prep-memoire` | règles de §6, §3.5 et §10 ; réponses de Q-A1 à Q-G1 ci-dessous, « Résultats de `prep-memoire` » |

**Bancs préparatoires demandés** (écrits par un agent de mesures, aucune logique du moteur,
aucun `unsafe`) : `bench/prep-maths/` et `bench/prep-memoire/`. La demande détaillée — boucles,
tailles, types, candidates avec versions et options, questions et règles de décision — est
versée à `docs/plan/P1-bancs-preparatoires/core.md`. Chaque choix qu'un banc tranche, avec sa
règle en une phrase. **Depuis DEC-130** (2026-11-18), aucun seuil relatif ne protège plus
l'option en place : entre deux options mesurées, celle qui est plus rapide au-delà du bruit
de DEC-103 est prise, quelle que soit la taille du gain ; un écart dans le bruit garde l'option
en place et se remesure ; quand chacune gagne sur un point, on combine avant de choisir. Les
règles ci-dessous sont écrites ainsi ; l'ancien seuil est rappelé entre parenthèses. Les
budgets absolus (90 % rendus, 100 µs par lecture, 10 % de la mémoire libérée pour Q-A4) ne
changent pas. Aucun verdict déjà rendu ne change (§3.11.3, « Résultats de `prep-memoire` ») :
pour les maths, aucun écart hors du bruit ne tombait sous 10 % ; pour la mémoire, les deux
écarts hors du bruit sous 10 % (parcours des blocs à 65 536 emplacements) relèvent de Q-C2,
déjà tranchée en combinant ; Q-C1 est tranchée par DEC-129.

| Question | Ce qu'elle tranche | Règle de décision |
|----------|--------------------|-------------------|
| Q-M1 | le dessous de chaque famille de boucles des maths (§3.11.3) | parmi les candidates qui couvrent la famille, la plus rapide hors du bruit (DEC-122, DEC-103), des deux côtés ; dans le bruit, glam |
| Q-M2 | rien dans le cœur (DEC-122) : information pour l'export | part de résultats de glam `f64` identiques au bit près à la bibliothèque du moteur web compilée en natif sur la machine de mesure, publiée pour `export-web.md` ; l'identité avec la cible WebAssembly reste à vérifier à l'export |
| Q-M3 | une voie SoA par `wide` | pour une boucle, dès que `wide` est plus rapide que glam en AoS hors du bruit (DEC-123) ; la rotation en série, mesurée à part (`prep-maths-rotation.json`) : `wide` plus rapide hors du bruit que la méthode réécrite et que glam |
| Q-M4 | `ultraviolet` ou `wide` direct | `ultraviolet` seulement s'il est plus rapide que `wide` direct au-delà du bruit (DEC-130 ; était : 10 %) et couvre ce que les lots demandent |
| Q-M5, Q-M6 | rien : information (voie NEON de glam ; niveau de CPU pour P7) | — |
| Q-A1 | mimalloc ou l'allocateur du système | mimalloc reste, sauf si l'allocateur du système est dans le bruit ou plus rapide sur A1 à A3 à 8 threads et rend la mémoire au moins aussi vite : la question remonte alors au mainteneur |
| Q-A2 | mimalloc 3 ou 2 | la 3, sauf si la 2 est plus rapide au-delà du bruit en moyenne sur A1 et A2 à 8 threads (règle de combinaison, « Résultats de `prep-memoire` ») sans rendre la mémoire moins vite (DEC-130 ; était : 10 %) ; lue sur la mesure au calme du complément 1 (DEC-129) |
| Q-A3 | forcer le retour au système (crate-frontière) | non si mimalloc 3 rend au moins 90 % de la mémoire libérée dans son délai de purge ; sinon la question remonte au mainteneur |
| Q-A4 | rendre la mémoire en « réutilisable » ou fermement (`Q-6` de la spec) | « réutilisable », si la hausse de la mémoire reprenable (`Reclaimable` de `footprint`) couvre au moins 90 % de ce qui a quitté l'empreinte en restant résident, 5 s après la libération, mimalloc 3 en activité ; sinon la question remonte au mainteneur ; sans objet si cette part est sous 10 % de la mémoire libérée |
| Q-B1 | l'arène de tâche | bumpalo, sauf si une autre est plus rapide par allocation au-delà du bruit (DEC-130 ; était : 20 %) et n'alloue rien dans le tas global en régime établi |
| Q-B2, Q-B3 | rien : information (coût des arènes partagées que le design n'offre pas ; arène face à un tampon typé gardé) | — |
| Q-C1 | le pool chez nous ou sur `slotmap` | **tranchée par DEC-129** : chez nous ; chaque opération où `slotmap` est plus rapide au-delà du bruit se corrige, en reprenant au besoin son idée, et `bench/pool` (L9) le vérifie : il ne doit rester aucun écart en faveur de `slotmap` au-delà du bruit (DEC-130 ; était : à 10 % près, sinon `slotmap` dessous) |
| Q-C2 | pool par blocs ou à plat | chaque forme gagne sur un point au-delà du bruit (la forme à plat en lecture et en parcours, les blocs à la croissance) : on combine (DEC-130) — blocs par défaut, forme à plat au choix par pool, avec `Refuse` (était : les blocs s'ils sont à 10 % près) |
| Q-D1 | la source du temps monotone | la bibliothèque standard, sauf si `quanta` est moins cher par appel au-delà du bruit (DEC-130 ; était : deux fois), monotone et sans thread de fond. **Revue par l'amendement 3 (DEC-228)** : « monotone » se lit **entre fils** (une lecture n'est jamais plus petite qu'une lecture publiée avant elle par un autre fil) ; `quanta` ne le tient que sur un même fil. Chaque source gagne sur un point : on combine (DEC-130) — `std::time::Instant` pour `MonotonicClock`, `quanta` pour `ThreadStopwatch` |
| Q-D2 | le défaut de `memory.pressure.poll_interval_ms` | 1 s reste si une lecture coûte moins de 100 µs ; sinon le défaut devient l'intervalle qui ramène la lecture à 0,01 % d'un cœur |
| Q-E1 | le compteur de tout le processus pour C-2 | celui qui compte juste ; à égalité, celui qui enveloppe mimalloc |
| Q-E2 | le compteur par thread pour C-2 | `allocation-counter` s'il compte juste avec d'autres threads qui allouent ; son coût est publié, sans seuil |
| Q-F1 | le hachage des tables du socle | le plus rapide hors du bruit en recherche ; à égalité, `foldhash` |
| Q-G1 | un anneau par thread ou une file partagée pour le journal | l'anneau par thread, sauf si la file partagée est plus rapide par écriture au-delà du bruit à 8 et à 12 écrivains (DEC-130 ; était : à 10 % près) ; dans le bruit, l'anneau reste et `bench/journal` remesure |
Ajouts de la seconde passe à la demande : partie C, témoin « par blocs » à côté du témoin à
plat (Q-C2) ; partie E, `allocation-counter` par thread (Q-E2) ; partie G, anneau par thread (`rtrb`) face à une file partagée
(`crossbeam-queue`) (Q-G1).

Réponses de Q-M1 à Q-M6, mesurées (`bench/resultats/P1/prep-maths.json`, §3.11.3), lues avec
DEC-122 et DEC-123 : glam sous la plupart des calculs ; méthode de Trillion3D réécrite chez
nous, hors du bruit, pour M4-rotate (`f32`, `f64`) et pour M6, M7 et M8 en `f32` isolés ; séries
`wide` pour M1 (`f32`, `f64`), M5 `f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`) et M9, hors du
bruit aux quatre tailles ; `ultraviolet` écarté ; Q-M2 gardée comme information pour l'export ;
voie NEON de glam gagnante sur certaines boucles et perdante sur d'autres ; `apple-m2` dans le
bruit face à `apple-m1`. Rotation en série, mesurée à part (`bench/resultats/P1/prep-maths-rotation.json`) : `wide` (`f32x4`, `f64x2`).

**Tests et mesures de DEC-136** (§3.12) :

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| rôles | démarrer `p1-simulation` (programme `Game`, construit sans les options) en `solo`, puis en `local_pair`, puis en `host`, `join`, `scripted_player`, puis en `server` | `engine_role_needs_what_it_needs` (lot L7) | `solo` : une seule piste ; `local_pair` : `engine.role_needs_option {option: "paired-tracks"}` ; `host`, `join`, `scripted_player` : `engine.role_needs_module`, avec la commande qui débloque ; `server` : `engine.role_needs_host {host: "server"}`, puisqu'un programme `Game` n'admet pas ce rôle ; tous au démarrage. Le démarrage en `local_pair` **avec** l'option est le test `local_pair_role_starts_a_pair` de `frame-L9` |
| un jeu solo n'embarque rien du multijoueur | un jeu d'essai de la crate `t3dd_project` (deux petits paquets du dossier de ses tests, l'un qui active une option du multijoueur d'une crate factice, l'autre non) ; puis `p1-simulation` construit sans les options | `build_mark_reports_multiplayer_options` (lot L8, sur le jeu d'essai) ; l'étape `module-presence` sur `p1-simulation` (passe LT6, quand l'exemple existe) ; `bench/session-solo`, partie « binaire » (`frame.md` §12) | la marque dit l'état exact des options dans les deux cas ; sur `p1-simulation`, `rollback`, `paired-tracks`, `replication` absentes, et le graphe résolu le confirme |
| programme serveur | un jeu d'essai qui construit pour l'hôte `server` avec un module qui ne nomme pas `server` | `server_graph_refuses_client_module` (passe LT1, test du contrôle `dev.crate_graph.check`) | refusé, avec le module et la raison |
| calcul identique d'une architecture à l'autre | sous l'option `deterministic`, un jeu d'entrées choisies (bornes, sous-normaux, grands arguments trigonométriques, sommes de séries) ; et la fonction aléatoire à compteur sur 10⁴ clés | `deterministic_values_match_fixture`, `counter_random_matches_fixture` (lot L2), joués par la CI sur macOS (aarch64), Linux et Windows (x86-64) | chaque résultat égal au bit près aux valeurs figées dans le dépôt ; wasm32 entre à P8b |
| coût de `math.deterministic` | les séries de `bench/maths-enveloppe` avec l'option allumée | `bench/maths-enveloppe` (L9) | publié `[à mesurer]` ; mêmes résultats au bit près entre deux exécutions |

**Tests et mesures de la seconde passe** (2026-11-18) :

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| cadence rationnelle sans dérive (DEC-181) | instants de 24 h d'images à 24000/1001, 30000/1001, 60000/1001 et 120/1, calculés par `Rate::instant_ns` et comparés à la fraction exacte calculée par une autre voie (`k = q × num + r`) ; **inverse corrigé** (§3.13, DEC-223) : pour chaque image de la journée et la première du jour suivant, `index_at_ns(instant(k)) = k` et `index_at_ns(instant(k + 1) − 1) = k` ; les mêmes contrôles sur 10⁶ images depuis la première dont le produit dépasse 2⁶⁴, aux trois cadences de 1001 ; et le cas qui a fait trouver le défaut, l'image 1 à 120 (8 333 333 ns rend 1, 8 333 332 ns rend 0) | `rate_instants_exact_over_a_day` (L1) | aucun écart, aucune image perdue ni doublée |
| écriture d'une cadence | `120`, `24000/1001`, `48/2` (rendue `24`), `0/1`, `29.97`, `1000000001` | `rate_text_roundtrip`, `rate_decimal_refused_with_hint`, `rate_period_under_ns_refused` (L1) | formes canoniques ; zéro refusé ; décimal refusé avec `30000/1001` en indice ; période sous la nanoseconde refusée (`base.rate_period_under_ns`) |
| instants de cadences différentes | comparaisons et `rescale` dans les trois arrondis, bornes de 64 bits | `rational_time_compares_across_rates` (L1) | exact ; aucun débordement |
| code temporel | 10⁶ numéros d'image à 30000/1001 et 60000/1001, avec et sans images sautées, aller et retour ; numéros sautés ; passage de 24 h | `timecode_drop_frame_roundtrip`, `timecode_skipped_number_refused` (L1) | aller-retour exact ; numéros sautés refusés ; jours rendus à part ; valeurs de référence publiques figées dans `crates/t3dd_base/tests/fixtures/` |
| horloge murale | 10⁴ lectures | `wall_time_sample_brackets_monotonic` (L1) | `at` croissant ; `at` et `at` + incertitude compris entre deux lectures monotones prises avant et après l'échantillon (l'écart exact des deux lectures internes ne se voit pas de l'extérieur) |
| file un-à-un pour le fil du son (étude `etude-audio.md`) | un producteur et un consommateur à pleine vitesse, file pleine et vide ; instants datés à `48000/1` comparés à des pas à 120 | `spsc_ring_never_waits_nor_allocates` (L4) ; `rational_time_compares_across_rates` (L1) | aucune attente ni allocation après la création ; comparaison exacte |
| nom court de `t3dd_base` | 1, 31 et 32 octets ; majuscule, point, chiffre en tête | `name_key_grammar_and_bounds` (L1) | 1 à 31 acceptés ; le reste refusé, jamais tronqué |
| identité d'asset (T-IO-3) | forme textuelle de 32 chiffres, aller-retour, refus d'une forme fausse | `asset_id_text_roundtrip` (L1) | exact |
| étiquettes de couleur et de lumière | forme textuelle de chaque valeur | `color_space_and_units_text_stable` (L1) | stable, refus d'une forme inconnue |
| coût du temps rationnel | coût par pas face à la cadence entière ; dérive sur 24 h ; aller-retour du code temporel sur 10⁶ valeurs | banc préparatoire **`prep-temps-rationnel`** (étude `etude-usages-hors-jeu.md` §12, B1 ; fiche écrite dans `docs/plan/P1-bancs-preparatoires/core.md`, `5ba746a` ; banc écrit, `6125e64`), mesuré **après** la validation (DEC-223) ; ses comptes d'exactitude, valables sur toute machine, ont déjà fait corriger l'inverse (§3.13) | règle : la cadence rationnelle reste (décidée) ; défauts pris en attendant et règles : points C-M1 (voie `den = 1`, gardée par défaut) et C-M2 (au-delà de 64 bits, formule unique par défaut) du §13 |
| sujet du journal | enregistrements avec et sans sujet, relus, filtrés | `journal_subject_roundtrip` (L5) | même taille de 128 octets ; filtre exact ; zéro allocation |
| module bloqué (DEC-142) | un module témoin qui `needs` un fait absent, puis présent, posé par un **double des faits** (la table de faits que lit l'hôte des modules, remplie par le test : `setting.fact.simulate` n'arrive qu'avec `reglages-L4`, après L6) | `blocked_module_says_why` (L6, avec le double) ; c'est la même table que remplit `setting.fact.simulate`, dont l'écriture est prouvée par les tests de `reglages-L4` : les deux couvrent le chemin, sans dépendance nouvelle | `module.list` le dit bloqué avec la capacité ; `module.enable` refuse par `module.blocked` ; il s'allume quand le fait apparaît, si son état demandé est « allumé » |
| allocateur par cible (DEC-153) | la ligne qu'écrit `project.module.generate` pour `aarch64-apple-ios`, `aarch64-linux-android`, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc` et `x86_64-unknown-linux-gnu`, réglage `auto` puis forcé | `allocator_line_follows_target` (L8) ; la CI compile le socle pour une cible iOS et une cible Android (`workspace.md` §15.17) | système sur iOS et Android, mimalloc ailleurs ; la marque de construction le dit |
| gros blocs directs (T-CPU-9) | allouer et libérer 1, 4, 16, 64 Mio ; empreinte par `/usr/bin/footprint` ; temps par appel | **B3**, complément de `prep-memoire` (fiche écrite, `5ba746a`), puis `bench/alloc-frame` | retenu si ≥ 90 % rendus et coût dans le bruit du banc d'allocation courant |
| mimalloc récent (DEC-154) | A1 à A3 et A5 avec 3.3.2 et la dernière 3.x, machine au calme | **B1**, complément de `prep-memoire` (fiche écrite, `5ba746a`) | écart publié ; une perte au-delà du bruit revient au mainteneur |
| pré-chauffage (T-CPU-10) | défauts de page sur les 300 premières frames de `p1-simulation`, avec et sans | **B2**, partie de `bench/alloc-frame` (L9) | gardé s'il les réduit au-delà du bruit |
| ce que la machine de mesure ne teste pas (T-CPU-16) | règles du socle sur des pages de 4, 16 et 64 Kio par faits fournis ; conseil des grandes pages sous Linux | `rules_hold_on_4_16_64_kib_pages` (L3), `huge_page_advice_reported` (L3, CI Linux) | valeurs attendues ; conseil accepté ou refus dit |
| largeur figée et pas de fusion sous `deterministic` (T-CPU-13) | lecture du texte des séries ; valeurs figées comparées sur aarch64 et x86-64 | `deterministic_has_no_mul_add` et `deterministic_values_match_fixture` (L2, CI des trois systèmes) | aucun appel ; égalité au bit près |
| `fearless_simd` (T-CPU-12) | séries M1, M5 à M9, `f32` et `f64`, quatre tailles, face à `wide` | **B5**, complément de la rotation de `prep-maths` (fiche écrite, `5ba746a`) | la plus rapide hors du bruit (DEC-130) ; x86-64 conçu |
| latences du journal (T-CPU-14) | p50, p99, p99,9 d'un appel retenu, 1, 4 et 8 écrivains, lecteur qui suit | **B4**, `bench/journal` (L9) | publiées ; aucune dégradation hors du bruit de 1 à 8 écrivains |
| handle compact (T-CPU-11) | un témoin de 32 bits face à `RawHandle` | **B6**, `bench/pool` (L9) | règle de §6.7, lue avec DEC-130 (gagnant partout : ajouté ; gagnant ici et perdant là : au choix par pool) |
| projet prêt pour git (DEC-145) | `project.create` dans un dossier vide, puis `project.vcs.generate` deux fois, puis avec `project.vcs.prepare = false`, puis sans Git LFS dans le chemin | `project_create_prepares_git`, `vcs_generate_is_idempotent`, `vcs_prepare_off_writes_nothing`, `lfs_missing_is_reported` (L8, CI des trois systèmes) | fichiers et configuration attendus ; le second passage ne change rien ; rien d'écrit si coupé ; LFS absent dit, le reste fait |
| manifeste facile à fusionner | ajouts et retraits de modules dans le désordre | `module_manifest_lines_sorted` (L8) | dépendances de module rangées par nom, une par ligne |
| étalonnage de l'horloge selon la plateforme | durée de l'étalonnage de `quanta` au démarrage (`ThreadStopwatch::calibrate` depuis l'amendement 3) | `bench/demarrage` (L9) | publiée par plateforme quand c'est possible ; si elle pèse sur un démarrage (téléphone, console), un amendement la sort du chemin de démarrage (étude, `core-L7`) |

**Tests et mesures de la troisième passe** (2026-11-18) :

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| une seule réduction vers le repère de la caméra (T-MON-2) | une transformation composée en `f64` puis réduite, à 10, 100, 1 000 et 6 400 km de l'origine, contre le calcul exact en `f64` | `camera_relative_error_bounded` (L2) | erreur sous un ulp de `f32` de la distance à la caméra |
| tirage à compteur identique (T-MON-7, T-EFX-25) | les valeurs de référence publiées de Philox 4×32-10, puis 10⁴ clés ; sur arm64, x86-64 et `wasm32-wasip1` | `counter_random_matches_fixture` (L2), étape `xarch-identity` (`core-LT7`) | égal au bit près |
| tirage sans état | les mêmes tirages faits dans un ordre mélangé, sur 1, 2 et 8 threads | `counter_draw_order_independent` (L2) | mêmes valeurs |
| file un-à-un dans les deux sens (T-AUD-2) | 10⁶ structures envoyées et rendues, sonde d'allocation dans le consommateur | `spsc_round_trip_returns_ownership` (L4) | zéro allocation, zéro verrou ; tout revient |
| `stop` rend tout (T-JEU-6) | un module témoin qui inscrit un de chaque sorte, arrêté et repris cent fois | `module_restart_leaves_nothing` (L6) | liste vide après chaque arrêt ; ce que l'hôte retire est dit |
| `declare` rejouable (T-JEU-6) | `declare` appelé deux fois, valeurs comparées | `declare_replays_identically` (L6) | égales |
| types de l'extension (DEC-209) | `1.4..2.0`, `trusted_rust`, `isolated_wasm` ; une plage vide ; une version hors plage | `extension_types_text_stable` (L1) | formes stables ; vide et hors plage refusés |
| empreinte de chargement (T-JEU-3) | un descripteur témoin dont chacun des trois champs diffère | `load_fingerprint_mismatch_refused_readably` (L6) | refus qui nomme le champ |
| budget mémoire par classe d'appareil (DEC-211, DEC-215) | faits fournis : `device.class` à chaque valeur, mémoire permise de 512 Mio à 64 Gio | `memory_budget_follows_device_class` (L3) | le plus petit des deux ; pools et caches bornés par lui |
| mémoire qui ne revient pas au système | fait `memory.returns_to_system = false` fourni ; `memory.trim` de portée `allocator` | `allocator_trim_refused_where_memory_never_shrinks` (L3) | refusé par `memory.release_unavailable` ; les arènes gardées |
| coût d'un tirage | série « tirage » | `bench/maths-enveloppe` (L9) | publié `[à mesurer]` |

### Résultats de `prep-memoire`

**La mesure.** `bench/resultats/P1/prep-memoire.json` (fiche : `bench/prep-memoire/README.md`),
départ le 2026-11-18 à 01 h 17 UTC, commit mesuré `4979a19`
(`4979a193b10434d0bd92bda7422836d9fe1f1f4f`, arbre propre au départ et à la fin), Rust 1.100.0
(`rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0`), Apple clang 21.0.0 et cmake 4.4.3
pour les bibliothèques C ; machine de mesure (MacBook Pro `Mac14,6`, Apple M2 Max, 8 cœurs
performance et 4 efficacité, 96 Gio, macOS 27.0 `26A428`), sur secteur, mode haute
performance, sans alerte thermique avant ni après ; profil `release` redit, niveau `apple-m2`.
35 min de mesure (2 087 s), 152 lancements, aucun en échec, 921 comparaisons, aucune sans
réponse. 21 échantillons par cas et par thread ; 10 processus neufs par mode et par allocateur
pour A5, 20 pour A6, 10 pour la monotonie de D1. Médiane et écart interquartile (EIQ) ; le
verdict de bruit est celui que publie le banc (DEC-103 : un écart ne compte que s'il dépasse
deux fois le plus grand EIQ des deux séries). ns = nanoseconde ; « paire » = une allocation et
sa libération.

**La machine n'était pas au repos** (permis par DEC-103 ; le résultat écrit
`machine_at_rest: false`, « a compiler or Cargo ran before or after the run »). Charge des
autres programmes, en pourcentage d'un cœur : 374 % au départ (le banc part sous 400 %), de 35
à 1 015 % après chaque lancement (médiane 244 %), 277 % à la fin ; moyenne de charge sur une
minute de 3,8 à 35,1. Des programmes Node.js, une machine virtuelle, Docker et l'indexation de
Spotlight ont tourné tout du long ; **la compilation Rust d'un autre projet** (`rustc`, `cargo`)
est vue après 77 des 152 lancements, du milieu de la deuxième passe à la fin. La colonne
« Charge » dit, ligne par ligne, ce qui en dépend : les comparaisons à 8 et 12 threads (A1,
A2, A3, G) en sont les plus touchées, leurs EIQ le montrent ; celles d'un seul thread ont des
EIQ fins ; les relevés de mémoire de A5 n'en dépendent pas (même valeur dans chaque processus
d'un mode).

| Question | Chiffres lus | Charge | Décision |
|----------|--------------|--------|----------|
| Q-A1 système ou mimalloc | A1 à 8 threads : mimalloc 3 plus rapide hors du bruit à 64 octets (6,8 contre 31,1 ns la paire), à 256 octets libérés en ordre inverse (18,3 contre 97,8), à 1 Kio (68,6 contre 463,5 et 71,1 contre 484,4) ; dans le bruit à 16 octets et à 256 octets libérés dans l'ordre. A2 (4 paires producteur → consommateur) et A3 (croissance jusqu'à 256 Kio, 4 Mio, 64 Mio ; alternance 120 et 136 Kio) dans le bruit. A5 : ni l'un ni l'autre ne rend quoi que ce soit en 5 s | touchée (EIQ jusqu'à 96 ns pour le système) ; l'écart à 1 Kio vaut 3,3 fois le seuil du bruit | **mimalloc reste** : la première condition de la règle (« le système dans le bruit ou plus rapide sur A1 à A3 ») n'est pas remplie ; rien ne remonte |
| Q-A2 mimalloc 3 ou 2 | A1 à 8 threads : la 2 plus rapide hors du bruit à 1 Kio (13,6 contre 68,6 ns ; 13,8 contre 71,1 : 5,0 et 5,2 fois) ; dans le bruit à 256 octets (9,4 contre 18,3 ; 9,1 contre 18,9 : environ 2 fois, l'EIQ de la 3 étant de 7 ns) et à 16 et 64 octets (la 3 y est devant de 7 à 20 %). A2 dans le bruit aux quatre tailles (EIQ de 108 à 171 ns). A5 : les deux ne rendent rien. Hors de la règle, pour information : sur 1 thread, la 3 est 22 à 25 % plus rapide à 16 et 64 octets (5,1 à 5,3 contre 6,8 ns, EIQ sous 0,3 ns), hors du bruit ; sur 4 threads, 19 à 24 % plus rapide, hors du bruit, sauf à 64 octets libérés dans l'ordre (5,35 contre 6,82 ns, EIQ 1,26 : dans le bruit) ; la 2 est 1,3 fois plus rapide à 1 Kio sur 1 thread (12,4 à 12,7 contre 15,9 à 16,5 ns) ; à 1 Kio, l'écart grandit avec les threads : 1,3 fois à 1 thread, 3,1 à 3,4 à 4, 5,0 à 5,2 à 8, 6,6 à 8,0 à 12 | A2 illisible ; les chiffres d'un thread sont nets | **version 3**, par la règle : la 2 n'est pas lisiblement « au moins 10 % plus rapide sur A1 et A2 » (A2 dans le bruit : repli de DEC-103, la 3) ; lue avec DEC-130, la question devient « plus rapide au-delà du bruit en moyenne », et elle se tranche sur la mesure au calme. Lecture au mainteneur : question 10, répondue (a) (DEC-129) : la 3 reste, remesurée au calme |
| Q-A3 forcer le retour au système | A5, mimalloc 3, 1 Gio en blocs de 64 Kio, puis libéré : empreinte rendue **0 %** à 0, 10 et 100 ms, 1 s, 1,5 s et 5 s, processus au repos comme en activité (10 processus sur 10 par mode, minimum et maximum à 0) ; résident rendu 0 %. Pour comparaison : mimalloc 2 0,05 %, système 0 %, jemalloc 0 %, **snmalloc 99,4 % dès la libération** | aucun effet lisible : chaque processus d'un mode donne la même valeur | **la règle échoue** (0 % pour 90 %) : la question remonte au mainteneur, question 11, répondue (a) (DEC-129) : les voies sûres se mesurent d'abord (complément 2) ; en attendant, rien n'est forcé (§6.4) |
| Q-A4 « réutilisable » ou ferme | mimalloc 3, mode actif, 5 s : G = 0 Mio, hausse de `Reclaimable` 0 Mio ; le banc applique la règle : « sans objet ». snmalloc, même appel du système : G = 1 020 Mio, hausse de `Reclaimable` 1 020 Mio, soit 100 % | aucun effet lisible | **sans objet** pour mimalloc ; `Q-6` de la spec : **« réutilisable »**, lecture de l'architecte sur la mesure de snmalloc, à confirmer par Q-A3 bis (§2) |
| Q-B1 l'arène de tâche | ns par objet : aucune autre arène n'est 20 % plus rapide que bumpalo, nulle part ; bumpalo est plus rapide hors du bruit à 16 octets sur 1 thread (et 4 threads à 100 000 objets) que `bump-scope` (qui y est 14 à 17 % plus lente), que la réserve de `bump-scope` (15 à 19 %) et que `blink-alloc` (11 à 12 %) ; dans le bruit partout ailleurs. bumpalo : **0** allocation du tas global par frame une fois chaude, à toutes les charges (maximum 0 sur 100 frames comptées) ; le témoin « tas » en fait de 1 017 à 800 136 | 4 et 8 threads touchés ; 1 thread net | **bumpalo** |
| Q-B2 arènes partagées (information) | prise et rendu d'un membre, par frame : `blink-alloc` 0,04 à 0,17 µs ; `bumpalo-herd` 0,07 à 0,13 µs sur 1 thread, 0,8 à 8,1 µs sur 4 et 8 ; réserve de `bump-scope` 0,2 à 0,26 µs sur 1, 1,6 à 9,4 µs sur 4 et 8 ; toutes trois allouent par moments dans le tas global (jusqu'à 7 allocations dans une frame) | touchée | rien à choisir : confirme que le partage n'est pas offert (§6.1) |
| Q-B3 capacité gardée (information) | face à bumpalo : plus rapide hors du bruit à 16 octets sur 1 thread (1,26 et 1,39 fois), dans le bruit ailleurs ; 0 allocation par frame | 1 thread net | rien à choisir : les deux formes restent |
| Q-C1 pool chez nous ou `slotmap` | §6.2 : par un handle valide, le témoin sûr lit 33 à 34 % moins vite que `SlotMap` sur trois cas hors du bruit (dont un pool de 1 024 emplacements), aussi vite ailleurs ; par un handle périmé dont l'emplacement a resservi, `SlotMap` est plus rapide hors du bruit sur 8 cas sur 9 (1,2 à 2,1 fois) ; par un handle périmé sur un emplacement libre, le témoin est plus rapide à 1 024 emplacements, dans le bruit ailleurs ; il parcourt 1,2 à 7,7 fois plus vite partout ; face à `DenseSlotMap`, il lit aussi vite par un handle valide, moins vite par un handle périmé, parcourt jusqu'à 3,7 fois moins vite et retire 2 à 9 fois plus vite | un thread ; EIQ fins à 1 024, plus larges à 1 048 576 | la lettre de la première règle mettait `slotmap` dessous ; **tranché par le mainteneur** (question 12, DEC-129, lu avec DEC-130) : notre pool reste, ses retards lisibles se corrigent, `bench/pool` vérifie (§6.2) |
| Q-C2 pool par blocs ou à plat | §6.2 : blocs 33 à 41 % plus lents en lecture et 12 à 65 % en parcours à 1 024 emplacements, hors du bruit ; au-delà du cache, la lecture est dans le bruit et le parcours aussi, sauf à 16 octets et 1 048 576 emplacements (55 %) et à 65 536 emplacements (16 et 64 octets : 7 et 5 %, hors du bruit mais sous 10 %) ; pire insertion qui fait grandir : 9,5 à 11,0 µs par blocs, 0,44 à 3,24 ms à plat, à 1 048 576 emplacements | un thread | **les deux** : blocs par défaut ; la forme à plat devient un choix par pool, `Refuse` imposé (`memory.pool.layout`, §9) |
| Q-D1 l'horloge | `quanta` 1,29 ns par appel (EIQ 0,05) contre `std` 17,28 ns (EIQ 0,14), 13,4 fois ; 0 lecture à rebours sur 10⁸ appels, 8 threads, 10 processus, pour l'une et l'autre ; 1 thread dans le processus avant et après le premier appel de `quanta` | un thread ; écart 56 fois le seuil | **`quanta`** (§3.3) ; **revu par l'amendement 3 (DEC-228)** : le compte de reculs ne comparait que des lectures d'un même fil ; l'essai entre fils (8 × 100 000, `release`) en trouve 61 760 et 64 825 pour `quanta`, jusqu'à 959 ns, aucun pour `std` : `MonotonicClock` sur `std`, `ThreadStopwatch` sur `quanta` |
| Q-D2 coût d'une lecture de la pression | 1,66 µs par lecture (99e centile 2,44 µs) ; 4 allocations et 1 réallocation, 29 à 37 octets selon le compteur | faible | **1 s reste** (`memory.pressure.poll_interval_ms`, §9) ; allocations publiées (§6.6) |
| Q-E1 compteur de tout le processus | `cap` et `stats_alloc` exacts seuls (3 relevés sur 3) ; parmi 7 threads qui allouent, aucun des deux (ils comptent tout le processus : attendu) ; coût de `cap` : 1,2 à 2,5 fois mimalloc 3 sur 1 thread, 1,6 à 1,8 µs la paire à 8 threads | coût touché à 8 threads | **`cap`** : à exactitude égale, celui qui enveloppe mimalloc |
| Q-E2 compteur par thread | `allocation-counter` exact seul et parmi 7 threads (3 sur 3) ; coût 1,1 à 1,5 fois l'allocateur du système sur 1 thread, dans le bruit à 8 sauf à 16 octets (1,45 fois) | coût touché à 8 threads | **retenu** : tests par thread de C-2 et `boundary_allocates_nothing` de `commandes.md` |
| Q-F1 le hachage | §3.4 : `rustc-hash` plus rapide que `foldhash` hors du bruit sur 5 des 8 recherches (1,30 à 1,75 fois), dans le bruit sur 3, jamais plus lent ; les deux, 1,7 à 6,9 fois la table de la bibliothèque standard | un thread : faible | **`rustc-hash`** pour `FastMap` ; pour les clés venues de l'extérieur, `SeededMap` (ajout de l'architecte, §3.4 : `foldhash` à graine tirée de l'entropie, ou SipHash pour les tables exposées à un attaquant ; ce coût-là n'est pas mesuré en dehors de SipHash) |
| Q-G1 le journal | §3.5 : **dans le bruit au sens de DEC-103** (seuils 926 et 662 ns ; écarts interquartiles de la file : 463 et 331 ns). Pour information : médianes de 43,8 et 15,6 ns par écriture pour l'anneau contre 458 et 378 ns pour la file, à 8 et 12 écrivains ; quartiles sans recouvrement (237 contre 45,8 ns à 8, 201 contre 16,9 ns à 12) ; l'anneau perd 16 et 53 % des enregistrements, la file 0,05 et 0 % | très touchée : 12 écrivains et un lecteur sur 12 cœurs, plus la charge | **l'anneau par thread**, par le repli de la règle ; le chiffre ne tranche rien |
| Références de la partie A (information) | snmalloc face à mimalloc 3 : dans le bruit sur les petits blocs, 6 fois plus rapide à 1 Kio à 8 threads (11,3 contre 68,6 ns), mais **2,3 à 2,8 fois plus lent** sur un tampon qui croît jusqu'à 64 Mio (de 6,7 à 32,8 ms par cycle contre 2,9 à 11,7 ms, hors du bruit de 1 à 12 threads) et sur 4 Mio à 1 thread ; il rend 99,4 % du Gio libéré dès la libération. jemalloc : 2,3 à 3,6 fois plus lent que mimalloc 3 sur 1 thread de 16 à 256 octets, hors du bruit ; médianes meilleures à 1 Kio à plusieurs threads, dans le bruit ; 2,3 fois plus lent hors du bruit sur la croissance jusqu'à 64 Mio à 8 threads ; ne rend rien en 5 s | 8 et 12 threads touchés ; 1 thread net | rien à choisir par une règle ; snmalloc revient à la question 10 (c) |
| A6 démarrage (information) | mimalloc 3 : empreinte à l'entrée de `main` 1,61 Mio, résident 2,31 Mio ; première allocation de 16 octets 1,56 µs, de 1 Mio 2,13 µs ; du lancement à `main` 2,65 ms | touchée (temps de lancement) | `EX-16` (§2) |

**Où une règle ne s'applique pas proprement** (lectures de l'architecte, écrites ; au mainteneur
de les confirmer, §13) :

- **Q-A2.** La règle lit A1 et A2 ensemble ; A2 est illisible sur cette machine chargée, et A1
  se contredit selon la taille : la 3 gagne nettement sur les petits blocs à peu de threads, la
  2 gagne de 5 fois à 1 Kio à 8 threads, un écart qui grandit avec les threads. La fiche du banc
  avance une explication, que le source confirme sans la prouver : dans la version 3, une page
  libérée retourne à l'arène commune et la libération lit l'horloge et une valeur partagée par
  tous les threads (`_mi_arenas_collect`, `page.c`, `arena.c` de la version embarquée).
  Appliqué : la 3 (repli). Question 10, répondue (a) (DEC-129) : la 3 reste et les deux
  versions se remesurent au calme. **Règle de combinaison pour cette mesure**, écrite avant
  elle (complément 1 de la demande) et lue avec DEC-130 : à 8 threads, pour chacun des huit
  cas de A1 (16, 64, 256 et 1 024 octets, deux ordres de libération) et des quatre cas de A2
  (4→4), on prend le rapport des médianes, temps de la 2 sur temps de la 3, s'il est **hors du
  bruit**, et 1 s'il est dans le bruit (DEC-103 : aucun écart lisible). La 2 remplace la 3 dès
  que la **moyenne géométrique des douze rapports est sous 1** — elle gagne au-delà du bruit en
  moyenne, quelle que soit la taille du gain —, sans rendre la mémoire moins vite (A5) ; à 1
  (tout dans le bruit), la 3 reste et se remesure ; au-dessus, la 3 reste. Combiner les deux
  versions, comme DEC-130 le demande quand chacune gagne sur un point, n'est pas possible ici :
  un processus n'a qu'un allocateur global, d'où la moyenne. Les tailles comptent à égalité,
  faute de savoir lesquelles le moteur demande le plus : c'est une supposition, dite. Cette
  règle ne se lit que sur la mesure au calme : sur les chiffres chargés d'aujourd'hui, elle
  donnerait 0,76 (seuls les deux cas de 1 Kio sont hors du bruit), et c'est justement pourquoi
  le mainteneur a demandé de remesurer avant de changer.
- **Q-A3.** La règle ne prévoyait pas un retour nul : elle remonte au mainteneur, avec les
  voies trouvées depuis (§6.4). Question 11.
- **Q-A4.** La règle est sans objet pour mimalloc ; la réponse à `Q-6` se lit sur un autre
  allocateur qui fait le même appel du système. Lecture écrite au §2, à confirmer par
  Q-A3 bis sur mimalloc lui-même.
- **Q-C1.** La règle supposait `slotmap` au moins aussi bon que le témoin partout ; il lit plus
  vite par un handle valide sur trois cas (gros objets, dont un petit pool) et par un handle
  périmé sur un emplacement resservi dans 8 cas sur 9, mais parcourt bien moins vite, et n'a
  pas de blocs. Tranché par le mainteneur (question 12, DEC-129) : notre pool, corrigé là où
  `slotmap` est plus rapide.
- **Q-F1.** La règle choisit un hachage par défaut ; elle ne dit rien des clés qu'un autre que
  le moteur choisit. Ajouté par l'architecte : `SeededMap` pour celles-là (§3.4), sans question
  (aucune dépendance de plus, et la règle reste appliquée là où le moteur choisit ses clés).

**Ce qui reste non mesuré, ou que cette machine ne tranche pas.**

- La vitesse de la libération depuis un autre thread (A2) : dans le bruit partout ; elle se
  relira sur une machine calme (`EX-3`, question 10).
- Ce que rendent, et ce que coûtent, les voies de la question 11 : le délai de purge à zéro
  (rendu, et ralentissement de A3), le coup de pouce, et `mi_collect` : non mesurés ; c'est le
  complément 2 de la demande (Q-A3 bis), qui vérifie aussi « réutilisable » (`Q-6`) sur
  mimalloc lui-même.
- Le facteur de `memory.pool.default_block_bytes` : une seule taille de bloc mesurée (64 Kio).
- La cause de l'écart de lecture entre le témoin et `SlotMap` sur les gros objets : non
  expliquée par la taille des emplacements (80 contre 72 octets à 64 octets d'objet).
- Le temps de build de snmalloc (bibliothèque C++ construite par `cmake`) : hors du banc.
- La purge que mimalloc compte à la fin des processus de A5 (255 purges, 1 017 Mio), alors
  que l'empreinte et la mémoire engagée n'ont pas bougé : non expliquée.
- Linux et Windows : la demande les écarte ; rien n'en est mesuré.

Tests unitaires : handles (génération retirée au bout du compteur, forme textuelle
aller-retour), pools par blocs (aucun déplacement à la croissance, générations gardées à la
remise d'un bloc), `FrameBuffer` (aucune opération ne libère sauf `release_capacity`), noms
(concurrence, longueur, `name.get` sans internement), `IdSource` (mêmes identifiants depuis le même état,
plages disjointes de `split`, unicité sur 10⁷), `SequencedRing` (lecteurs concurrents qui ne
voient jamais un enregistrement à moitié écrit), journal (perte comptée quand un anneau est
plein), tri des modules (départage déterministe, domaines en double refusés).

Exemple : `examples/p1-simulation`, partagé par les designs de P1 ; ce design le crée et en
possède le manifeste, `main.rs`, le `README.md` et les tests C-2 (lot L7, §14), et y apporte
l'installation de l'allocateur, la liste générée des modules, `memory.*`, `journal.*` et
`module.*`. Les bancs de ce §12 sont au lot L9.

## 13. Écarts, risques, questions ouvertes

### Préparation de la validation (DEC-223, 2026-11-19)

Le mainteneur valide les designs **sans attendre les mesures préparatoires** (DEC-223). Pour
chaque point qui attend une mesure, ce design dit donc le défaut qu'il prend en attendant (l'option
la plus probable d'après ce qu'on sait déjà), le banc qui tranchera et la règle qui choisira : entre
deux options mesurées, la plus rapide au-delà du bruit l'emporte, quelle que soit la taille du gain ;
dans le bruit, le défaut reste et se remesure ; quand chaque option gagne sur un point, on les combine
avant de choisir (DEC-103, DEC-130). Là où c'est possible, le défaut est un réglage déclaré
(DEC-105) : changer d'option sera alors un changement de valeur, pas une réécriture. Le code part sur
ces défauts ; la mesure les corrige par amendement. Aucun défaut ne suppose un trait de la machine de
mesure (DEC-148) : ceux qui dépendent du matériel restent des règles, et un verdict pris sur une
machine ne vaut que pour elle. Le design reste `SOUMIS`.

**Ce qui change dans cette passe**

| Point | Où | Ce qui change |
|-------|----|---------------|
| **Défaut réel** : l'inverse `index_at` (`⌊ns × num / (10⁹ × den)⌋`) ne rendait pas l'image de départ quand la période n'est pas un nombre entier de nanosecondes (l'image 1 à 120 images par seconde, 8 333 333 ns, rendait 0) ; `prep-temps-rationnel` compte de 1 381 020 à 6 912 000 images fausses par jour, de 24000/1001 à 120, par des calculs en entiers valables sur toute machine | §3.13, §4, §12, §14 (L1) | forme corrigée et prouvée : `⌊((ns + 1) × num − 1) / (10⁹ × den)⌋`, la dernière image qui commence au plus à `ns` ; `index_at_ns` prend un `Nanos` de 64 bits ; une cadence de période inférieure à la nanoseconde est refusée (`base.rate_period_under_ns`, test `rate_period_under_ns_refused`) ; `rate_instants_exact_over_a_day` vérifie `index_at(instant(k)) = k` et `index_at(instant(k + 1) − 1) = k` sur chaque image d'une journée et au-delà de 64 bits |
| `core-L1` et `core-L3` n'attendent plus les bancs | §14 | ils codent les défauts des points C-M1 à C-M8 ci-dessous ; la mesure ne change que des valeurs ou, pour C-M1, C-M2 et C-M8, quelques lignes derrière une interface inchangée |
| la version 2 de mimalloc devient une valeur | §4, §6.7, §9 | `memory.allocator` prend `mimalloc_v2` (l'option `v2` de la crate `mimalloc`, par une option `mimalloc-v2` de `t3dd_alloc` que la liste générée allume) ; `auto` garde la version 3 |
| les deux voies sûres du retour de la mémoire sont écrites | §4 (`TrimScope`), §6.4, §9 | L3 écrit le coup de pouce derrière `memory.release.on` (défaut `never` : rien n'est forcé, DEC-129) ; la portée `allocator` de `memory.trim` est refusée tant que ce réglage vaut `never` |
| les tampons directs ont un repli par valeur | §6.7, §9 | `memory.block.direct_min_bytes` admet `never` (tout `DirectBuffer` sur un `Vec`) |
| le handle compact lu avec DEC-130 | §6.7, §12 | gagnant partout : ajouté ; gagnant ici et perdant là : au choix par pool |
| texte resté d'avant la passe de cohérence : le vidage des caches décrit comme une tâche de service hors du graphe | §3.9 (lignes `ordonnanceur.md` et `frame.md`), §6.4, réponse à `reglages.md` 3 | le vidage des caches est le nœud S5 du lot de service ; le vidage du journal, la lecture de la pression et la relecture de la topologie sont des tâches de service à charge fixe, hors du lot ; `install`, `stop`, `settings_changed` au nœud S3. Le reste du design le disait déjà, et `module.install_budget_fraction` est bien une part du budget du lot (§3.7, §5, §9) : vérifié, rien d'autre à aligner |

**À trancher par la mesure** (chaque ligne : le point, le défaut pris en attendant, le banc, la règle)

| N° | Point | Défaut pris en attendant | Réglage ? | Banc qui tranchera | Règle qui choisira |
|:--:|-------|--------------------------|-----------|--------------------|--------------------|
| C-M1 | la voie `den = 1` du temps rationnel (§3.13) | la branche `den = 1` calcule en 64 bits tant que le produit y tient (la formule entière) : une division de 64 bits est une instruction, une de 128 bits un appel de fonction | non : même valeur au bit près (quelques lignes de `Rate`) | `prep-temps-rationnel`, T1, règle 2 | la branche ne part que si la formule unique de 128 bits est plus rapide au-delà du bruit que l'entière à chaque cadence entière ; dans le bruit, elle reste et se remesure (DEC-103) |
| C-M2 | au-delà de 64 bits (§3.13 ; après environ 3,6 jours à 60000/1001) | la formule unique de 128 bits, chemin long compris | non (idem) | `prep-temps-rationnel`, famille `past_64_bits`, **complétée de la forme décomposée** (`k = q × num + r`) : une forme à ajouter au banc | la forme décomposée prend le chemin long, et seulement lui, si elle est plus rapide au-delà du bruit à chaque cadence où elle s'applique ; dans le bruit, la formule unique reste |
| C-M3 | mimalloc 3 ou 2 (Q-A2, question 10, DEC-129) | la version 3 (`memory.allocator = auto`) | oui : `memory.allocator` (`mimalloc_v2`), prise d'effet au build | complément 1 de `prep-memoire`, au calme | règle de combinaison de DEC-129 : moyenne géométrique des douze rapports (temps de la 2 sur temps de la 3, 1 dans le bruit) sous 1, sans rendre la mémoire moins vite (A5) : `auto` donne `mimalloc_v2` hors des téléphones ; à 1, la 3 reste et se remesure ; au-dessus, la 3 reste |
| C-M4 | rendre la mémoire au système (Q-A3 bis, question 11, DEC-129) ; et la lecture « réutilisable » de `Q-6` | rien de forcé : `memory.release.on = never`, `memory.allocator.purge_delay_ms = 1 000` ; « réutilisable » | oui : ces deux réglages (et `memory.release.nudge_bytes`, `nudge_delay_ms`) | complément 2 de `prep-memoire`, joué avec les deux versions de mimalloc si `core-L0` en prend une plus récente (recommandation de la demande, retenue) | la première voie dans l'ordre de la question 11 qui rend au moins 90 % de la mémoire libérée en empreinte à 1,5 s, sans ralentir A3 ni A4 au-delà du bruit : le délai à zéro donne `purge_delay_ms = 0` (posé par ce qui lance le processus, §6.4) ; le coup de pouce donne `memory.release.on = trim` ; aucune : la question 11 revient au mainteneur avec les chiffres. « Réutilisable » se confirme si la hausse de `Reclaimable` couvre au moins 90 % de ce qui quitte l'empreinte |
| C-M5 | la dernière 3.x de mimalloc (DEC-154) | celle que prend `core-L0` (au moins 3.4.1), 3.3.2 sinon, dit | une ligne de version de `core-L0` | complément B1 de `prep-memoire` | écart publié ; une perte au-delà du bruit revient au mainteneur : DEC-154 a pris la version pour ses corrections (nœuds mémoire, blocs de plus de 4 Gio), pas pour sa vitesse (DEC-102) |
| C-M6 | les gros tampons rendus au système (T-CPU-9) | le bloc direct sur `memmap2` au-dessus de max(2 Mio, 128 pages) | oui : `memory.block.direct_min_bytes`, ou `never` | complément B3 de `prep-memoire`, puis `bench/alloc-frame` (L9) | au moins 90 % rendus et un cycle complet (prendre, toucher, rendre) dans le bruit du même tampon pris à mimalloc, ou plus rapide : la taille d'où il gagne devient le défaut ; nulle part : `never` |
| C-M7 | le pré-chauffage (T-CPU-10, DEC-194) | `arenas_and_pools` sur toute plateforme | oui : `memory.prefault` | B2, partie de `bench/alloc-frame` (L9), plateforme par plateforme | `off` seulement sur la plateforme où B2 montre un gain dans le bruit ; allumé ailleurs, y compris là où B2 n'a pas tourné |
| C-M8 | le handle compact de 32 bits (T-CPU-11) | le handle de 64 bits, seul | non : une forme de donnée ; s'il entre, au choix par pool | B6, `bench/pool` (L9) | gagnant au-delà du bruit sans perdre ailleurs : ajouté ; gagnant ici et perdant là : au choix par pool (DEC-130) ; dans le bruit : rien |
| C-M9 | notre pool à plat face à `slotmap` (Q-C1, DEC-129) | notre pool, ses retards de lecture corrigés en reprenant l'idée de `slotmap` (une génération qui dit l'occupation) | non | `bench/pool` (L9) | aucune opération plus lente que `slotmap` au-delà du bruit ; sinon on corrige encore, par amendement s'il le faut ; l'avance au parcours gardée |
| C-M10 | les méthodes réécrites des maths et les enveloppes (DEC-122) | les quatre méthodes réécrites (mesurées plus rapides par `prep-maths`) ; les enveloppes en ligne | non | `bench/maths-enveloppe` (L9) | une méthode réécrite n'est gardée que plus rapide que glam au-delà du bruit, sinon glam ; une enveloppe qui coûte au-delà du bruit est corrigée (forme, attribut) |
| C-M11 | `fearless_simd` face à `wide` (T-CPU-12) | `wide` | non | complément B5 de `prep-maths` | la plus rapide au-delà du bruit, série par série ; un verdict pris sur NEON ne vaut que pour aarch64 : sur x86-64, `wide` reste jusqu'à ce qu'une machine x86-64 le mesure (DEC-148 ; réponse à la question 2 de la demande) |
| C-M12 | le journal : anneau par thread ou file partagée (Q-G1) | l'anneau par thread (`rtrb`) | non | `bench/journal` (L9, avec B4) | la file partagée seulement si elle est plus rapide par écriture au-delà du bruit à la moitié et à la totalité des cœurs de la machine mesurée (8 et 12 sur la machine du moment) ; dans le bruit, l'anneau reste |
| C-M13 | les tailles et les parts par défaut : `memory.arena.initial_bytes` et `memory.pool.default_block_bytes` (4 pages lues), `memory.arena.high_water_window_s` (10 s), `journal.thread_ring_records` (1 024), `journal.history_records` (65 536), `module.install_budget_fraction` (0,25 du lot de service), `memory.release.nudge_bytes` (64 Mio) et `nudge_delay_ms` (le délai de purge plus 100 ms) | les valeurs du §9 (les tailles qui dépendent du matériel restent des règles sur la page lue : seul leur facteur se mesure) | oui, tous | `bench/alloc-frame`, `bench/journal`, `bench/demarrage` (L9) ; complément 2 pour le coup de pouce | facteurs et fenêtres : parmi les valeurs mesurées, celle dont les frames sont plus régulières au-delà du bruit ; dans le bruit, celle qui garde le moins de mémoire ; anneaux : le plus petit sans aucune perte en régime établi sur `p1-simulation` ; historique : au moins 10 s du débit mesuré ; part d'`install` : gardée tant qu'aucun `install` de l'exemple ne la dépasse, un dépassement étant un défaut du module (§3.7) |
| C-M14 | le plafond mémoire par classe d'appareil (`memory.budget.class_cap_bytes`) | les valeurs du §9 | oui | bancs de mémoire de P7 (téléphones) et de P8b (navigateurs) | hors de P1 : relues à ces chantiers |

Se mesurent sans rien choisir (publiés) : C-2 au banc (`bench/alloc-frame`), les allocations des
services, le coût de `math.deterministic` et d'un tirage (`bench/maths-enveloppe`), l'étalonnage de
l'horloge par plateforme et la durée du démarrage (`bench/demarrage` ; 20 ms ne vaut que sur la
machine de mesure du moment), la vitesse de la libération depuis un autre thread (A2, `EX-3`), la
taille de l'annuaire et le poids d'un module. Les temps de build (EX-10, T-BUILD-4) : `workspace.md`
§15.

**Ce que les bancs doivent changer** (transmis par l'agent qui conduit ; ce design n'écrit pas dans
`bench/`) : `prep-temps-rationnel` ajoute à sa famille `past_64_bits` la forme décomposée de C-M2, et
son contrôle des images perdues ou doublées prend l'inverse corrigé (aujourd'hui, il compte, comme il
le doit, les fautes de l'ancienne forme).

**Questions au mainteneur : toutes tranchées.** Les seize questions du design sont tranchées (DEC-108 à
DEC-113, DEC-129, DEC-147, DEC-189, DEC-193, DEC-194 ; texte et réponses plus bas) ; tout ce qui se
tranche par la mesure est dans la table ci-dessus. Les deux lectures des architectes qui restaient,
17 et 18, sont tranchées le 2026-11-19 par **DEC-224**, chacune selon la recommandation : **17 (a)**
et **18 (a)**. Leur texte reste ci-dessous pour mémoire ; §3.2 et §11 (alternatives) suivent.

17. **« Ajuster module par module » (DEC-113)** — **tranchée : (a), DEC-224** (un module se garde
    ou se retire par sa marque dans le projet du jeu, pas par une option à chaque préparation), et la marque à trois valeurs qui le sert (`all`,
    `test`, `development`, §3.2). *Pour l'auteur d'un jeu* : c'est la façon de dire qu'un module
    reste dans la sortie « test » mais part de la sortie « production », ou ne vit qu'en
    développement.
    (a) **recommandé** — l'auteur change la **marque d'un module dans son projet**, par une commande
    (`project.module.set`) ou d'un clic dans la fenêtre des modules ; chaque préparation lit les
    marques ; le choix est gardé dans le projet, le même à chaque préparation ;
    (b) une option propre à chaque module, choisie à chaque préparation (`t3dd-dev-<module>`) : un
    choix à refaire à chaque fois, et autant de combinaisons à construire et à tester que de
    modules marqués ;
    (c) les deux.
18. **Un projet créé avant l'arrivée d'un module de la liste par défaut** (la lumière indirecte,
    P10 ; §3.2) — **tranchée : (a), DEC-224** (le moteur signale, l'auteur ajoute lui-même). *Pour l'auteur d'un jeu* : son projet, créé aujourd'hui, ne peut pas encore prendre
    ce module, qui n'existe pas.
    (a) **recommandé** — à l'arrivée du module, le moteur le signale (« pris par défaut dans un
    nouveau projet, absent de celui-ci ») et l'auteur l'ajoute d'une commande ou d'un clic : son
    projet ne change jamais sans lui ;
    (b) l'outil l'ajoute de lui-même à la mise à jour du moteur : le jeu gagne le module sans rien
    faire, mais pèse plus et coûte plus à la carte graphique sans l'avoir demandé ;
    (c) rien n'est signalé.

### Passe de cohérence (2026-11-19) : ce qui a changé, et où

Écarts relevés par la relecture de cohérence des designs soumis. Le design reste `SOUMIS`.

| Écart | Où | Ce qui change |
|-------|----|---------------|
| deux boucles de dépendances et une dépendance vers une couche plus haute : `t3dd_command` ↔ `t3dd_module` et `t3dd_settings` ↔ `t3dd_module` (l'annuaire `KnownModule` était dans `t3dd_module`, qui dépend des deux), `t3dd_settings` → `t3dd_engine` (`HostKind` était dans la façade) ; `HostSet` n'était défini nulle part | §3.1, §3.6, §3.8, §4, §14 (L1, L6) | `HostKind`, `HostProfile`, `HostSet` et `KnownModule` sont des formes de donnée sans comportement de `t3dd_base`, comme `ModuleName` et `PlayerId` ; `HostSet` est défini (un bit par hôte) ; `t3dd_command` et `t3dd_settings` ne nomment plus ni `t3dd_module` ni la façade ; `core-L1` les écrit |
| un objet, deux noms | §3.6, §4, §6.1 | l'annuaire n'a qu'un nom, `&'static [KnownModule]` (`ModuleDirectory` de `commandes.md` retiré) ; `ModuleDeclarations::settings` prend `SettingSetDecl`, le nom de `reglages.md` ; l'envoi d'une commande par un système est `DeferredWriter::send` d'`ecs.md`, plus `CommandSender` |
| hôtes du module `scene` sans `server` (DEC-136) | §3.2 | `editor`, `tool`, `game`, `server`, comme `scene.md` §3.2 |
| `t3dd_settings_macros` absente de la table du socle | §3.2 | ajoutée (`reglages.md` §3.2) |
| `setting.fact.get` citée, jamais déclarée | §12 | `setting.fact.list`, que `reglages.md` §9 déclare |
| domaine `settings` au pluriel dans trois noms de réglage | §3.7, §9, §12 | `setting.facts_override`, `setting.freeze_warn_ms` (domaine au singulier, `commandes.md` §9.3, qui ajoute aussi `base`, `math` et `ecs` aux domaines du socle) |
| `module.install_budget_fraction` écrit « 0,25 du pas visé », 2,1 ms à 120 pas par seconde, soit le lot de service entier (`frame.md` §3.6, amendement `fbc4886`) | §3.7, §4, §5, §9 | 0,25 **du budget du lot de service** : 1/16 du pas avec les deux défauts, 0,52 ms à 120 pas par seconde ; bornes 0,01 à 1, unité une part du lot ; S4 et S5 ont le reste du lot |
| vidage du journal et relecture de la topologie écrits dans le lot de service | §3.5, §3.7, §5 | tâches à charge fixe de la bande `Service`, hors du lot, sans monde (`frame.md` §3.8, `ordonnanceur.md` §3.12) ; le lot part en bande `Frame` ; le vidage des caches reste le nœud S5 du lot |
| fait `cpu.level_ratio` sans fournisseur écrit (`ordonnanceur.md` §3.25 point 3) | §14 (L7) | la façade l'écrit au registre, comme `cpu.throttled` |
| `module.install_budget_fraction` lu avec un lot de « 0,25 du pas » ; `frame.service.budget_fraction` est un entier diviseur (défaut 4) ; le partage du reste du lot | §3.7, §9 | « 1/`frame.service.budget_fraction` du pas » ; S4 a `ecs.apply.batch_budget_fraction` du pas, borné par ce qui reste du lot, S5 a le reste (`frame.md` §3.6) |
| ancienne forme de S5 (`World::trim` dans les nœuds parallèles) | §3.7, §5, §6.4 | `trim_nodes(world)` en parallèle, un nœud par magasin, puis, dans le nœud exclusif, `World::trim` et le vidage des modules (`ecs.md` §4, `frame.md` §3.8) |
| « machine de référence » dans la raison d'`engine.module_prepare_warn_ms` | §9 | « machine de mesure du moment », comme au §2 (Q-7) |
| annuaire estimé sur 60 modules | §3.6, §14 (L7) | environ 70 (les tables du §3.2) : de l'ordre de 3,5 Kio ; le test `directory_bytes_reported` de L7 tranche |
| « machine de référence » pour le seuil de démarrage | §2 (Q-7) | « machine de mesure du moment » (DEC-148, point 3), et ce que devient le seuil sur une autre machine de mesure |
| la ligne `t3dd_base` de `tools/crates.tsv` dit « errors and the log » ; le journal est dans `t3dd_journal` | §14 (L0) | `core-L0` corrige la description et régénère `docs/architecture/crates.md` (fichier produit par `tools/gen-carte-crates.sh`, qui ne se modifie pas à la main) |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, et où

Elle reprend les études verrouillées de l'audio, de l'interface en jeu, des grands mondes, des effets
visuels et du code de jeu (DEC-185 à DEC-206), et l'étude de l'éditeur (DEC-207 à DEC-210 ; lignes T-AUD, T-UI, T-MON, T-EFX, T-JEU). P1 prévoit, il
ne code pas les chantiers suivants. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| T-MON-1, T-MON-2 : une seule réduction vers le repère de la caméra, matrices en double | §3.16 point 1, §4, §8 ; L2 | `WorldAffine`, `camera_relative` dans `t3dd_math` | `camera_relative_error_bounded` |
| T-MON-7, T-EFX-25, T-ECS-6 : un seul générateur, à compteur, au socle | §3.16 point 2, §4, §8, §12 ; L2, LT7 | `t3dd_math::draw` (Philox 4×32-10) ; l'ECS, les effets et la génération s'en servent ; aucun `rand` pour la génération | `counter_random_matches_fixture` (valeurs publiées), `counter_draw_order_independent`, étape `xarch-identity` |
| DEC-192, DEC-202, DEC-205, T-EFX-27 : modules de l'interface, des effets, du monde, du code de jeu | §3.2, §3.16 point 3 | noms réservés et place dans le jeu par défaut ; domaines `ui`, `effects`, `input`, `water`, `traffic`, `editor` dans la liste alignée, `world` au socle avec ses sous-domaines cédés ; effets jamais sur l'hôte `server` | contrôle des hôtes |
| T-AUD-2 : file un-à-un dans les deux sens | §3.16 point 4 ; L4 | rien de neuf : `SpscRing` ; la règle « le fil audio ne détruit rien » | `spsc_round_trip_returns_ownership` |
| DEC-203, T-JEU-3, T-JEU-6 : contrat de module rechargeable | §3.6, §3.16 point 5, §4 ; L6 | clé `reloadable`, `LoadFingerprint`, liste tenue par l'hôte ; crate-frontière du rechargement après le dossier de DEC-086 seulement | `module_restart_leaves_nothing`, `declare_replays_identically`, `load_fingerprint_mismatch_refused_readably` |
| DEC-209, DEC-207 (étude de l'éditeur) : types de l'extension ; l'éditeur jamais dans un jeu livré | §3.16 point 6, §4 ; L1 | `ExtensionApiVersion`, `ExtensionApiRange`, `ExtensionTrust` ; seule la vue de débogage en lecture seule reste, module `debug`, marque `test` | `extension_types_text_stable` ; contrôle des hôtes |
| DEC-211, DEC-212, DEC-215 : ce que l'export web demande au socle (chemin 1 : le module de jeu ; chemin 2 : le moteur dans le navigateur) | §3.16 point 8, §9 ; L3 (`memory.returns_to_system`, le budget), L7 (`host.caller_may_wait` et `device.class`, publiés par la façade), LT1 (`web-target`) | faits `host.caller_may_wait`, `memory.returns_to_system`, `device.class` ; `memory.budget_bytes`, `memory.budget.class_cap_bytes` ; profil `web-release` ; étape `web-target` ; coût natif nul | `memory_budget_follows_device_class`, `allocator_trim_refused_where_memory_never_shrinks` |
| demandes d'`ecs.md` et `commandes.md` (troisième passe) : cession des sous-domaines de `world` ; noms `input`, `water`, `traffic`, `editor` ; clé de `draw` tirée de `WorldSeed` ; `generated_id` et l'auteur chez eux | §3.2, §3.16 point 2, §4 | rédaction et API alignées | — |
| DEC-204, T-JEU-8, T-BUILD-1 amendé | §3.16 point 7 ; `ordonnanceur.md` §3.24 ; `workspace.md` §15.18 | rien dans le socle : ses structures rendent tout par `Drop` | `prep-panne-systeme` |

### Seconde passe d'amendement (2026-11-18) : ce qui a changé, et où

Elle reporte ce qui a été tranché depuis la soumission : les études verrouillées du socle
(`etude-p1-socle-memoire.md`) et de l'ordonnanceur (`etude-p1-ordonnanceur-frame.md`), avec
DEC-151 à DEC-154 et les lignes T-CPU-9 à T-CPU-16 et T-BUILD-4 de
`docs/regles/03-techniques-de-pointe.md` ; la règle d'or (DEC-142, DEC-148) ; le débogage et le
travail en équipe (DEC-143 à DEC-145, études `etude-debug.md` et `etude-equipe.md`) ; les usages
hors jeu (DEC-177, DEC-181 à DEC-184, étude `etude-usages-hors-jeu.md` §9.1) ; ce que demandent à
P1 les études des PNJ, de la physique, de l'animation et des assets. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-181 : cadence rationnelle, instant rationnel, code temporel avec images sautées, horloge murale | §3.3, §3.13, §4 ; lot L1 | `Rate`, `RationalTime`, `Timecode`, `WallTime` dans `t3dd_base`, avec leurs formes textuelles ; `UtcTime` garde l'audit | `rate_instants_exact_over_a_day`, `timecode_drop_frame_roundtrip` et cinq autres (§12) ; `prep-temps-rationnel` |
| DEC-181 : unités de lumière et espace colorimétrique déclarables | §3.3, §3.13, §4 ; L1 | `ColorSpace`, `PhotometricUnit`, des étiquettes ; la réflexion les porte (`ecs.md`) | `color_space_and_units_text_stable` |
| DEC-181 : fil « périphérique » ; « sans fenêtre » n'est pas « sans carte graphique » | §3.8, §3.13 | la règle et la place (`t3dd_tasks`, `ordonnanceur.md` §3.23) | test de `ordonnanceur.md` (`peripheral_thread_declared_and_listed`) |
| DEC-153 : allocateur du système sur téléphone et tablette | §3.14, §6.7, §9 ; L3, L8 | `memory.allocator`, ligne générée par cible, marque de construction | `allocator_line_follows_target` ; compilation du socle pour iOS et Android en CI |
| DEC-154 : mimalloc à la dernière 3.x | §6.7, §10 ; L0 | version prise par L0, écart publié | B1 |
| T-CPU-9 (MUST) : gros blocs rendus au système, sans `unsafe` | §6.7, §4, §10 ; L3 | `DirectBuffer<T: Pod>` sur `memmap2` ; limite écrite pour les pools | B3 |
| T-CPU-10 : pré-chauffage | §6.7, §9 ; L3 | `memory.prefault`, par le thread qui s'en sert | B2 (`bench/alloc-frame`) |
| T-CPU-7 amendé : grandes pages en réglage éteint | §6.3, §6.7, §9 ; L3 | `memory.huge_pages`, chemins par système, refus dit | `huge_page_advice_reported` (CI Linux) |
| T-CPU-11 : handle compact | §3.3, §6.7 | réservé, sans code ; le banc décide | B6 (`bench/pool`) |
| T-CPU-12 : `fearless_simd` | §3.14, §10 | au banc des maths seulement | B5 |
| T-CPU-13 (MUST) : `deterministic` fige les chemins | §3.12, §8 ; L2 | largeur des lots figée, `mul_add` des séries interdit, aucune bascule de fusion | `deterministic_has_no_mul_add`, `deterministic_values_match_fixture` (CI aarch64 et x86-64) |
| T-CPU-14 : latences du journal par centile | §3.5, §12 ; L9 | méthode de mesure de `bench/journal` | B4 |
| T-CPU-15 : troisième puits de profilage | §3.14, §8 ; `workspace.md` §15.17 | réservé ; branché en P2 | test du puits éteint (LT1) |
| T-CPU-16 : ce que la machine de mesure ne teste pas | §6.7, §12 ; L3 | tests de CI sur pages de 4, 16 et 64 Kio, grandes pages | `rules_hold_on_4_16_64_kib_pages`, `huge_page_advice_reported` |
| T-BUILD-4 : temps de build | §3.14, §8 ; `workspace.md` §15.10 | `wild` documenté sous Linux, frontal parallèle et Cranelift remesurés, unification des options lue | B7 |
| DEC-142, DEC-148 : tous les chemins écrits ; rien supposé de la machine | §3.2 (module bloqué), §3.6 (`needs`), §3.14 (table des chemins), §9 ; L6 | état `Blocked` d'un module, avec sa raison ; table capacité, chemin par plateforme, repli, état | `blocked_module_says_why` ; tests de CI |
| DEC-144 : domaines `debug`, `inspect`, `trace`, `replay` ; « le débogage ne change jamais la simulation » ; console et outils de débogage en modules marqués `test` ; dessin de débogage | §3.2, §3.5, §3.8, §3.15 ; L5 | appartenance des domaines, sujet du journal, place de `t3dd_debug_draw` | `journal_subject_roundtrip` ; `debug_tools_change_nothing` (`frame.md`) |
| DEC-145 : `project.create` prépare git, LFS, le pilote de fusion ; `project.vcs.generate` ; réglages partagés et locaux | §3.6, §3.15, §4, §9 ; L8 | `.gitignore`, `.gitattributes`, configuration locale, fournisseur de versions ; le fichier local des réglages ignoré (sa séparation : `reglages.md` §3.11) | `project_create_prepares_git` et trois autres |
| DEC-145, T-IO-3 (MUST) : identité d'asset indépendante du chemin | §3.3, §3.15, §4 ; L1 | `AssetId(u128)` dans `t3dd_base`, réexporté par `ecs.md` ; création et rangement avec P4 | `asset_id_text_roundtrip` (L1) ; P4 (collision, index) |
| étude du son (`etude-audio.md` §4) : commande datée à l'échantillon ; file sans attente un-à-un au socle | §3.13 ; L1, L4 | `RationalTime` à la cadence de l'appareil, sans type de plus ; `SpscRing` (`rtrb`) déjà offert, `triple_buffer` (MPL-2.0) refusé | `rational_time_compares_across_rates` ; `spsc_ring_never_waits_nor_allocates` |
| étude des assets : le cache de cuisson hors de git | §3.15, §9 (`project.vcs.ignore_patterns`) | dans la liste des fichiers ignorés | `project_create_prepares_git` |
| études des PNJ, de la physique, de l'animation, des usages hors jeu : leurs modules | §3.2 | `nav` et `npc` pris par défaut ; une table des modules au choix connus, avec leur marque et leur chantier ; noms en anglais | relecture de conformité de leurs designs |
| DEC-189 : noms des modules en anglais ; `tomllib` comme outil de contrôle du TOML 1.0 | §3.2, question 14 close ; `workspace.md` §15.17 | correspondance écrite ; A10 de `workspace.md` close | — |
| DEC-193 : deux types d'heure murale | §3.3, §3.13, question 15 close | rien de plus : la forme écrite est celle qui est retenue | `wall_time_sample_brackets_monotonic` |
| DEC-194 : pré-chauffage allumé par défaut, jugé plateforme par plateforme | §6.7, §9, question 16 close | la règle de B2 vaut par plateforme | B2 |
| DEC-190 : comportements de base des PNJ livrés en module éteint | §3.2 | nom réservé `npc_behaviors` | — |
| `workspace.md` §14 ne nommait pas la passe LT7 | §14 ; `workspace.md` §14 | LT7 décrite dans `workspace.md` §14, qui la reprend | — |

**Questions de la seconde passe, tranchées par le mainteneur le 2026-11-18** (fermées) :

14. **Les noms des modules des études** → **DEC-189** : en anglais, comme tout identifiant du code,
    alignés sur les domaines (`npc`, `nav`, `crowd`…) ; la correspondance est écrite au §3.2.
15. **L'horloge murale à côté de l'heure de l'audit** → **DEC-193** : deux types, `WallTime` pour se
    caler sur une horloge extérieure, `UtcTime` pour dater l'audit (§3.3, §3.13).
16. **Le pré-chauffage par défaut** → **DEC-194** : allumé par défaut, jusqu'à ce que B2 dise,
    **plateforme par plateforme**, s'il sert (§6.7).

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md` (« Un seul
serveur, trois tailles »), l'étude `docs/references/etude-multijoueur.md`. Le design reste
`SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| compositions | jeu solo, jeu en réseau, serveur dédié : un seul code de jeu, des choix de modules ; un module dit s'il vit sur un serveur (`hosts`) ; contrôle du graphe d'un programme serveur | §3.6 (contrôles), §3.12 (nouvelle) |
| preuve du solo léger | la marque de construction dit l'état des options `rollback`, `paired-tracks`, `replication` ; `project.module.check_presence` le rend | §3.6, §3.12, §12 |
| rôles | `engine.role` : `solo` (défaut), `local_pair`, `host`, `join`, `server`, `scripted_player` — nos noms, qui disent ce que fait la machine, distincts des rôles des pistes ; relation écrite entre hôte, profil de lancement et rôle ; la façade crée les pistes d'un rôle par commande, sans nommer les types d'une option ; refus au démarrage quand l'option, le module ou l'hôte manque (`engine.role_needs_host` pour `server` dans un programme `Game`) ; démarrage de `local_pair` décrit : piste principale créée comme en solo (même graine de rang), puis miroir adjoint avant le pas 0 | §3.12, §4, §9 (réglage, `engine.info`) |
| `math.deterministic` | où il est exigé (rejeu sur une autre architecture, jeu entre pairs, comparaison au bit près entre architectures), où il ne l'est pas (le défaut), ce qu'il garantit et ce qu'il ne garantit pas ; preuve : valeurs figées comparées en CI en x86-64 et aarch64 (`deterministic_values_match_fixture`), wasm32 à P8b | §3.12, §9, §12 |
| socle | `PlayerId` dans `t3dd_base` ; fonction aléatoire à compteur dans les « suites à graine » de `t3dd_math` | §3.12, §4 ; lots L1, L2 |
| module réseau par défaut | `net` pris par défaut, `server` non (DEC-147, question 13 close) ; `project.module.suggest` conseille de retirer un `net` qui ne sert pas | §3.2 (table), §3.12, §13 |
| serveur pilotable | le module `link` nomme l'hôte `server` (PIL-5) | §3.2 (`commandes.md` §3.16) |
| état de l'art, techniques, export | une ligne d'état de l'art (compositions d'un même code, rôles d'un même programme) ; `T-NET-1` ; les rôles à l'export | §8 |
| lots | L1, L2, L6, L7, L8, LT1, LT6 complétés ; **une passe nouvelle, LT7** : l'étape de `tools/check.sh` et de la CI qui construit et teste `t3dd_command`, `t3dd_ecs` et `t3dd_frame` avec et sans leurs options, après les lots qui écrivent ces options (elle était à LT1, trop tôt) | §14 ; `docs/plan/P1-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Le mainteneur a répondu aux neuf questions de ce design (DEC-108 à DEC-112) ; d'autres
réponses du même jour touchent aussi ce design (DEC-113, DEC-116 à DEC-118). Chaque réponse
est écrite sous sa question, plus bas. Le design reste soumis : il sera représenté avec les
résultats de ses bancs préparatoires (DEC-107), et ses `[à mesurer]` restent ouverts. *Depuis
DEC-223 (2026-11-19), il est validé sans attendre ses bancs : ses points ouverts ont chacun un
défaut et une règle (« Préparation de la validation », en tête du §13).*

| Réponse | Ce qu'elle change | Sections touchées |
|---------|-------------------|-------------------|
| Q1 → DEC-109, **remplacée par DEC-122** : la bibliothèque de maths de Trillion3D devait être versée dans `t3dd_math` | plus rien (voir la ligne DEC-122) | — |
| Q2 → DEC-108 : conseil suivi, le moteur conseille dans les deux sens | §3.10 n'est plus une proposition | §3.10 |
| Q3 → DEC-110 : une fenêtre de l'éditeur liste les modules, un interrupteur chacun, chaque clic est une commande | exigence pour `editeur.md` ; commandes `project.module.list`, `project.module.describe`, `project.module.set` ajoutées, `cascade` sur `project.module.remove` ; catalogue enrichi pour la fenêtre | §3.6, §9 (table et « Dans l'éditeur »), §14 (L8) |
| Q4 → DEC-108 : les quatre crates acceptées | aucun changement de fond | en-tête, §3.1 |
| Q5 → DEC-111 : aucun temps de compilation promis avant la mesure ; le plus rapide possible | les seuils proposés (socle, sans changement, froid) sont retirés ; le rapport de P1 les proposera | §2 (EX-10), §7 (`BLD-F1`), §11, §12 (EX-10) |
| Q6 → DEC-112 : la liste conseillée, plus la lumière indirecte | la liste par défaut est écrite, lumière indirecte comprise, nommée par une ligne de table jusqu'à P10 | §3.2, §3.10, §9 (`project.module.suggest`), §11 |
| Q7, Q8 → DEC-108 : conseils suivis | lecture de DEC-102 confirmée ; la pression se lit, sans `unsafe` | §3.11, §6.4 |
| Q9 → DEC-108, avec DEC-113 : marque par module, posée par commande ; deux sorties d'un jeu livré, « test » et « production » | conçu ici pour servir DEC-113 : la marque a trois valeurs (`all`, `test`, `development`) et deux options du jeu (`t3dd-development`, `t3dd-test`) ; « ajuster module par module » lu comme un changement de marque dans le projet, lecture des architectes confirmée par le mainteneur (DEC-224, question 17 (a)) ; `link` pris avec la marque `test` (clé `default-only-in`) ; les explications des commandes suivent `t3dd-test` | §3.2, §3.6 (marque de construction, contrôles), §9, §11, §12, §14 (L8, LT) |
| DEC-116 : le monde avance 120 fois par seconde | aucun défaut de ce design n'était à 60 Hz ; ce qui suit le pas est dit | §9 (« La cadence du monde ») |
| DEC-117 : une feature propre à une plateforme le dit | aucune feature de ce design ne l'est ; le contrôle va au lot LT | §3.6 (contrôles), §10, §14 (LT) |
| DEC-118 : Rust 1.100 | L0 refait la résolution et `cargo-deny` avec 1.100 | §10, §12, §14 (L0) |
| demande de `reglages.md` (§3.6) : quatre faits « dossiers de l'utilisateur » | la façade les lit et les fournit avec les faits `os.*` | §3.7 (étape 1), §3.9, §13 (attentes de `reglages.md`) |
| `scene.md` Q1 → DEC-108 : module `scene` au choix, pris par défaut | la réserve tombe | §3.2, §13 (attentes de `scene.md`) |
| Résultats de `prep-maths` (`bench/resultats/P1/prep-maths.json`, commit `0d8b7af`, 2026-11-17 ; au repos au sens du banc, lancé dans le mode de DEC-103) | les `[à mesurer : prep-maths …]` tranchés par les règles de la demande : glam sous la plupart des familles ; Trillion3D plus rapide hors du bruit pour M4-rotate (`f32`, `f64`) et M6, M7, M8 en `f32` (Q-M1) ; lots `wide` pour M6, M7, M8 en `f32` (Q-M3) ; `ultraviolet` écarté (Q-M4) ; M1 `f32` et M9 (Q-M3) et la vitesse de la méthode réécrite de M6 laissés au mainteneur (précisé par DEC-123, ligne suivante) | §3.11 (en tête, 3.11.2, 3.11.3), §10, §12, §14 (L2) |
| DEC-122 (remplace DEC-109) : calcul par calcul, la forme la plus rapide mesurée ; rien n'est versé de la bibliothèque de Trillion3D ; l'égalité avec le web passe à l'export | glam en général, `wide` pour les séries M6, M7, M8 `f32` ; la **méthode** de Trillion3D réécrite sous nos noms pour M4-rotate (`f32`, `f64`), M6, M7, M8 `f32` isolés, chaque avantage vérifié hors du bruit ; plus de « verser », plus de voie exacte (`exact`), plus de test de valeurs de référence du web ; `scalar::acos` et `scalar::trig` (fdlibm) n'entrent pas, slerp et M10 sur glam ; Q-M2 gardée comme information ; exigence à `export-web.md` ; la question de licence de fdlibm tombe (précisé par DEC-123, ligne suivante) | §3.11 (en tête, 3.11.1, 3.11.2, 3.11.3, 3.11.4), §4 (`exact` retiré), §8 (notions de Trillion3D, export web), §10, §11, §12, §13 (exigence à `export-web.md`), §14 (L2) |
| DEC-123 (précise DEC-122) : `wide` partout où il est plus rapide que glam hors du bruit ; la rotation en série par `wide` se mesure | le seuil de 1,5 fois tombe ; séries `wide` pour M1 (`f32`, `f64`), M5 `f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`) et M9, chacune hors du bruit aux quatre tailles mesurées ; les deux lectures sur M1 `f32` (`Affine3A`) et M9 (« toutes les tailles ») tombent ; la rotation en série par `wide` à mesurer, la plus rapide hors du bruit gagne (mesurée depuis : ligne « Rotation `wide` de DEC-123 mesurée ») | §3.11 (en tête, 3.11.2, 3.11.3, 3.11.4), §10, §12, §14 (L2) |
| Demande du mainteneur (2026-11-17) : le contrôle de conformité au lot d'outillage | LT possède aussi `tools/check-conformite.sh` (hors de sa section « Licences », qui reste au lot de la CI de P0) et reçoit les reports inscrits pour ce contrôle dans `docs/plan/ETAT.md` (lots `P1-conformity-script-fixes` et `P1-conformity-quoted-names`) | §14 (LT) |
| Relecture du banc `prep-memoire` : la règle de Q-A4 ne pouvait pas se calculer sous macOS (avec « réutilisable », le résident ne rend rien) | Q-A4 se lit sur ce qui quitte l'empreinte en restant résident, et sur la part que macOS en tient pour reprenable (`Reclaimable` de `/usr/bin/footprint`, relevé à ajouter au banc) ; seuils : 90 % reprenable, sans objet sous 10 % ; `memory.status` sous macOS compte l'empreinte | §2 (`Q-6`), §12 (Q-A4) ; demande du banc (`docs/plan/P1-bancs-preparatoires/core.md`, Q-A4) |
| Rotation `wide` de DEC-123 mesurée (`bench/resultats/P1/prep-maths-rotation.json`, commit `7cc865a`, Rust 1.100.0, au repos selon le banc) | la rotation en série prend `wide` : `f32x4` (1,82 à 2,03 fois la méthode réécrite, 3,73 à 4,11 fois glam) et `f64x2` (1,32 à 1,36 ; 1,78 à 1,87), hors du bruit aux quatre tailles ; la rotation isolée reste la méthode réécrite ; la lecture « dans le bruit, la méthode réécrite reste » tombe, sans objet | §3.11 (en tête, 3.11.2, 3.11.3, 3.11.4), §10, §12, §14 (L2) |
| Demande de l'architecte de `workspace.md` (amendement pour LT, sa question A3) | LT possède aussi `.github/workflows/ci.yml`, `bench/shared/**`, la ligne `members` du `Cargo.toml` racine (raccordée à la fusion, DEC-082) et les tests de listes de variables des bancs ; LT se livre en six passes LT1 à LT6 avec leurs attentes ; `dev.math_usage.measure` défini (éléments publics de `t3dd_math` nommés par crate, et ceux que personne ne nomme) ; deux points signalés : `bench/shared` tenu aussi par les lots de bancs en cours, et la section « Licences » de `tools/check-conformite.sh` que LT4 supprime | §3.11.4, §9, §14 (LT et texte qui suit) |
| Plan des lots de P1 (`docs/plan/P1-lots.md` §3.3, §4), décisions de l'agent qui conduit | L0 inscrit les six crates de P1 absentes de `tools/crates.tsv` (dont `t3dd_settings_macros`) et attend `core.md` et `commandes.md` validés (#1, #3) ; **L0b** nouveau : seul auteur avec L0 de `[workspace.dependencies]` pour P1, clés des cinq autres designs, après les sept validations, sans bloquer L1 (#13) ; L1 nomme `TickIndex` et `TrackId` (#4) ; L5 « réveil armé » (#22) ; L6 attend `ordonnanceur-L4`, `ecs-L6`, `frame-L3`, `commandes-L2`, `reglages-L2` et prend `module_change_waits_for_graphs`, `stopped_module_node_plans_nothing` (#5) ; L7 crée l'ordonnanceur et attache le conducteur (#23), possède `examples/p1-simulation` (manifeste, `main.rs`, `README.md`, entrée `members`, tests C-2 `tests/alloc_frame.rs` et `tests/alloc_per_task.rs`) et crée vides les fichiers des autres lots, table au §14 (#14, #18) ; L8 ne dépend plus de l'outil `t3dd` (#6) ; **L9** nouveau : les quatre bancs (#14) ; réglages de `t3dd_command` déclarés par la façade (#20, acceptée) | §3.7, §9, §12, §14 |
| Alignement de `commandes.md` (#20, son §4, §9.4, §14) | l'ensemble déclaré par la façade pour `t3dd_command` s'appelle `CommandCoreSettings` (domaines `command`, `job`, `event`, `session`, `script`, `gesture`, `confirmation`, `history`, `persist`) ; ses deux points d'entrée : `CommandSettingsValues` passée à `RegistryBuilder::new`, `Registry::apply_settings` appelée depuis `settings_changed` au nœud S3 ; L7 crée vides aussi les trois fichiers de `commandes-L8` dans l'exemple (`tests/commands_end_to_end.rs`, `tests/shipped_outputs.rs`, `scripts/commandes-demo.jsonl`) | §3.7, §9, §14 |
| Demandes de `workspace.md` (amendement LT, §15.16) D3 et D5 | `profiling.status` rend `mode` (`off`, `full`, `on_demand`), lu dans `t3dd_profiling::INSTRUMENTATION_MODE` (§9, L7) ; LT possède aussi `tools/conformity/**`, les quatre scripts `tools/gen-carte-crates.sh`, `gen-index-specs.sh`, `gen-squelette.sh`, `normaliser-etudes.sh` (retirés), tout `tools/check-conformite.sh` section « Licences » comprise (sous réserve de A2 ; A2 tranchée depuis en (a) par DEC-224 : retirée sans portage), et, dans les bancs qui recopient les listes, les copies, `LEFT_OUT_OF_XTASK` et leur `Cargo.lock` | §9, §14 (L7, LT) |
| Points restants du plan des lots (`docs/plan/P1-lots.md` §4, n° 25, 31, 35) | L7 attend `commandes-L3` (le manifeste de l'exemple nomme `t3dd_link`) ; L6 dépend de `reglages-L1` et reprend les demandes de `reglages.md` §14 (`settings_changed` au nœud S3, copies publiées, annuaire des modules) ; L7 reprend les siennes (faits, ligne de commande, les deux ensembles de la façade, gel, registre au conducteur, profil de lancement) ; fichiers neufs de l'exemple complétés : `tests/frame_transitions.rs` (`frame-L7`), `tests/settings_integration.rs`, `settings/platforms/*.toml` et le script de démonstration des réglages (`reglages-L6`) | §14 (L6, L7, fichiers de l'exemple) |
| Lecture de conformité (diff `7616056..db22750`, « à reprendre ») | `bench/shared` et « Licences » : règle de `workspace.md` §15.5 et question A2 ; méthodes réécrites gardées seulement si `bench/maths-enveloppe` les mesure plus rapides que glam hors du bruit, sinon glam ; Q-M2 : « identique à la bibliothèque du moteur web compilée en natif sur la machine de référence », la cible WebAssembly à vérifier à l'export ; « cinq familles, quatre méthodes » ; séries sans forme `wide` mesurées à `bench/maths-enveloppe` ; lots de `commandes.md` nommés ; LT4 ajoute `tools/conformity` à `members` ; `prep-maths-rotation.json` cité au §12 ; règle de Q-M1 au §12 alignée sur DEC-122 | §3.11.2, §3.11.3, §12, §13, §14 (L2, LT) ; demande du banc (`docs/plan/P1-bancs-preparatoires/core.md`, Q-M1, Q-A4) |
| demandes de `commandes.md` à la même date (DEC-110, DEC-113, son §13) | `project.module.list`, `describe`, `set` ; clé `default-only-in` ; les explications des commandes rattachées à `t3dd-test`, et dites par `check_presence` ; classes de `suggest`, `check`, `check_presence` : `control`, puisqu'elles lancent `cargo`, un processus qui écrit sur le disque (décision de l'agent qui conduit) | §3.2, §3.6, §9 |
| **Résultats de `prep-memoire`** (`bench/resultats/P1/prep-memoire.json`, commit `4979a19`, Rust 1.100.0, 2026-11-18 ; machine pas au repos, DEC-103 ; règles de la demande appliquées) | mimalloc reste (Q-A1), en version 3 (Q-A2, repli : A2 dans le bruit) ; mimalloc 3 ne rend rien en 5 s (Q-A3 : question 11) ; « réutilisable » retenu en lecture (Q-A4 sans objet pour mimalloc, `Q-6` lu sur snmalloc, à confirmer par Q-A3 bis) ; bumpalo (Q-B1) ; pools : blocs par défaut et forme à plat au choix par pool, `Refuse` imposé (Q-C2, réglage `memory.pool.layout`), forme à plat sur `SlotMap` par la lettre de Q-C1 (question 12) ; `quanta` sous `t3dd_base`, qui en prend sa seule dépendance (Q-D1) ; 1 s pour la pression (Q-D2) ; `cap` et `allocation-counter` (Q-E1, Q-E2), `stats_alloc` sort ; `rustc-hash` pour `FastMap` et `SeededMap` à graine pour les clés venues de l'extérieur (Q-F1) ; anneau par thread pour le journal (Q-G1) ; le test du vidage lit l'empreinte ; tous les `[à mesurer : banc préparatoire prep-memoire …]` remplacés, sauf la vitesse de A2, à relire sur machine calme ; trois questions au mainteneur (10 à 12) ; complément de banc proposé (demande, « Suite de la mesure du 2026-11-18 ») | en-tête, §2 (`EX-3`, `EX-4`, `EX-16`, `Q-6`), §3.1, §3.3, §3.4, §3.5, §3.7, §4, §6.2, §6.4, §6.6, §7, §8, §9, §10, §11, §12 (« Résultats de `prep-memoire` »), §13, §14 (L0, L1, L3, L4, L9) |
| **Réponses du mainteneur aux questions 10 à 12 (2026-11-18, DEC-129)** | question 10 (a) : mimalloc 3 reste, remesuré au calme (complément 1) ; question 11 (a) : d'abord le délai de purge à zéro et le coup de pouce, mesurés par le complément 2, la première qui rend 90 % en 1,5 s sans ralentir le reste ; rien de forcé d'ici là ; `brk_alloc` et la crate-frontière ne reviennent que si la question revient ; question 12 : **notre pool à plat reste** (conseil changé par la réponse : plus de `SlotMap` en attendant), ses retards lisibles face à `slotmap` se corrigent en reprenant au besoin son idée (génération qui dit l'occupation), `bench/pool` entre au lot L9 ; `slotmap` n'est plus une dépendance du moteur | §6.2, §6.4, §9 (`memory.trim`, `memory.release.*`, `memory.allocator.purge_delay_ms`), §10, §11, §12 (table des règles, Q-C1, ligne `bench/pool`), §13 (questions 10 à 12), §14 (L0, L3, L9) ; demande (« Suite de la mesure du 2026-11-18 ») |
| **DEC-130 : tout gain lisible compte, plus de seuil relatif entre deux options mesurées** | chaque règle de ce design et de sa demande qui gardait un seuil de 10 %, 20 % ou « deux fois » se lit au-delà du bruit (Q-M1, Q-M4, Q-A2, Q-B1, Q-C1, Q-C2, Q-D1, Q-G1, les méthodes réécrites des maths) ; quand chaque option gagne sur un point, on combine (Q-C2 ; impossible pour la version de mimalloc, d'où la moyenne de la règle de combinaison) ; **aucun verdict déjà rendu ne change** (aucun écart hors du bruit n'était sous l'ancien seuil, sauf deux parcours de Q-C2, déjà tranchée en combinant) ; les budgets absolus restent (90 % rendus, 100 µs par lecture, 10 % de Q-A4, 20 ms de démarrage) | §3.5, §3.11.3, §3.11.4, §6.2, §11, §12 (table des règles, « Où une règle… »), §13 (questions 10 et 12) ; demande (règles des bancs 1 et 2, compléments) |

**Écarts au brief.**

- Quatre crates de plus (`t3dd_collections`, `t3dd_journal`, `t3dd_module`, et l'outil
  `t3dd_project`) ; le journal quitte `t3dd_base` (§3.1). Coût : quatre lignes de
  `tools/crates.tsv`, rien à l'exécution.
- Le brief admet une crate-frontière pour l'allocateur de test : ce design n'en demande pas
  (§10).
- `t3dd_base` prend une dépendance tierce, `quanta`, que la mesure retient (Q-D1, §3.3) ; elle
  était jusqu'ici sans aucune dépendance. Coût : trois petits paquets compilés une fois ; gain :
  une lecture d'horloge 13,4 fois moins chère. **Depuis l'amendement 3 (DEC-228)**, ce gain ne vaut
  que pour une durée mesurée sur un même fil (`ThreadStopwatch`) ; tout instant comparé entre fils
  paie les 17 ns de `std::time::Instant` (`MonotonicClock`), dont chaque écriture retenue du journal.
- `t3dd_engine` ne « rassemble » pas les crates du moteur : elle n'assemble que le socle et
  les modules que le jeu lui passe (DEC-101).
- L'arène « de frame » du brief devient une **arène de tâche** : le partage entre tâches
  d'une étape n'est pas exprimable en Rust sûr avec des workers persistants (essai du §6.1) ;
  ce qui doit vivre plus longtemps qu'une tâche va dans un `FrameBuffer`. Coût : une donnée
  partagée entre tâches passe par un tampon possédé plutôt que par l'arène ; aucun verrou
  ni allocation en régime établi.
- La première passe réexportait les types de glam ; DEC-102 la fait passer à nos types
  enveloppes (§3.11.4). Coût : du temps de build dans `t3dd_math` seulement, mesuré.

**Ce que P0 a confié à ce design (« Reçu de P0 »).**

| Reçu | Réponse |
|------|---------|
| ordre de démarrage tiré du graphe, arrêt inverse (EX-4) | §3.7 : rang puis nom ; arrêt dans l'ordre inverse du tri |
| hôte, phase, plateformes par données (EX-3) | §3.6 (pas de phase : le graphe) |
| dépendances publiques et privées (EX-2) | §3.6 (`public-deps`, contrôle de `crate-graph`) |
| mesure « socle » et seuils (EX-10) | §12 |
| contrôle « pas de script de build sans justification » (DEC-094) | §3.6 : clé `build-script` et contrôle de `crate-graph` ; aucune crate de ce design n'en a |
| option « enregistrer seulement quand un profileur est connecté » | **amendement de `docs/design/workspace.md`**, lot d'outillage : une feature `instrumentation-on-demand` de `t3dd_profiling`, qui implique `instrumentation` et active l'option `ondemand` du client Tracy ; elle compile sur les trois systèmes (DEC-099). Recommandation : la prendre pour les sessions longues (éditeur, jeu lancé à la main) ; garder l'enregistrement complet pour une capture qui part du démarrage (bancs instrumentés, exemple de P0) |

**Demandes à l'amendement de `docs/design/workspace.md`** (lot d'outillage de P1), sous la
forme de commandes `dev.*` que le programme `t3dd` fédère (`commandes.md` §3.14) : les
contrôles de §3.6 dans `dev.crate_graph.check` ; `dev.math_api.check` et
`dev.math_usage.measure` ; la feature `instrumentation-on-demand`. Les commandes
`project.module.*` ne sont pas de l'outillage du dépôt : elles appartiennent à l'outil
`t3dd`, logique dans `t3dd_project` (lot L8, §14).

**Ce que les autres designs de P1 attendent de `core.md`** (leurs sections « Attendu de
`core.md` », relues le 2026-11-17 aux commits de l'en-tête ; tous en brouillon) :

| Design et attente | Réponse |
|-------------------|---------|
| `ecs.md` 1 : `define_handle!`, `RawHandle`, génération retirée au bout du compteur | **acceptée** (§3.3) |
| `ecs.md` 2 : `FrameBuffer`, `RetainedVec`, `TaskScratch`, `CacheAligned`, `BitSet`, `FastMap`, `ContentHash`, `NameId` | **acceptée** |
| `ecs.md` 3 : constructeurs et accesseurs publics de `WorldPosition`, `Vec3`, `Quat` ; « position plus décalage local tourné » en `f64` | **acceptée** : `from_array`, `to_array`, champs publics des types stockés, `WorldPosition::offset_rotated` (§4) |
| `ecs.md` 4 : `ModuleDeclarations::components`, `StartOutput` (systèmes, ressources, changements différés), `StopContext`, `RunningModule::trim` qui atteint le monde | **acceptée, la dernière partie remplacée** (§4) : `install`, `settings_changed` et `stop` reçoivent le monde par le `ServiceContext` (nœud S3) ; `trim` ne le reçoit plus : il passe dans le nœud exclusif de S5, module après module, sur ce que le module possède, et ce qu'un module garde dans le monde est vidé par `World::trim` de `ecs.md`, dans les nœuds parallèles de S5 (`frame.md` §3.8). Qui assemble les nœuds : **tranché** (tour d'accord final, point 1) : `frame.md` fournit le gabarit du pas, `ecs.md` les nœuds de systèmes et d'application, `ordonnanceur.md` compile (§3.7) |
| `ecs.md` 5 : étiquettes `ecs.storage`, `ecs.entities`, `ecs.deferred`, `ecs.log`, `ecs.index`, canal `ecs` | **acceptée** : `ecs.md` les déclare à son étape `declare` ; rien à ajouter ici |
| `ecs.md` 6 : comptage des allocations par thread | **acceptée** (`allocation-counter`, §10, §12) |
| `ordonnanceur.md` 1 : `WorkerArena`, `TaskScratch`, `end_stage`, `trim_requested_epoch` ; niveau (a) honoré, (b) non offert | **acceptée** ; §6.1 le dit comme un fait |
| `ordonnanceur.md` 2 à 4 : `CacheAligned`, `BoundedQueue<u64>` ; `register_current_thread` à chaque thread créé ou attaché ; page et ligne lues une fois et passées à `read_topology` | **acceptée** (`read_machine_memory_facts`, §6.3) |
| `ordonnanceur.md` 5 : aucune crate-frontière de son côté ; lecture sans allocation et empreinte restent ouvertes | **prise en compte** : §6.4 le dit ; aucune crate-frontière demandée ici non plus |
| `ordonnanceur.md` 6 : le contexte de démarrage donne l'ordonnanceur (`spawn_fixed`, `open_lane`, `arm_timer`) ; `StopContext` ferme voies et minuteurs ; `StartOutput` porte ses nœuds | **acceptée** : c'est `PrepareContext` depuis que `start` est coupé en `prepare` et `install` (§3.7, §4) ; l'assemblage des nœuds est tranché (ligne `ecs.md` 4) |
| `ordonnanceur.md` 7 et 8 : démarrage d'un rang par `spawn_boxed` et attente coopérative ; ordonnanceur créé avant tout module, arrêté en dernier | **acceptée** (§3.7, ordre de démarrage, étapes 5 et 7) |
| `frame.md` 1 et 2 : types de temps et conteneurs ; `SimInstant` chez lui | **acceptée** |
| `frame.md` 3 : `RunningModule::trim` reçoit un `ServiceContext` qui prête le monde de chaque piste | **remplacée par `frame.md` lui-même** (§3.8, `425f3ad`) : les étapes de service sont les nœuds S1 à S6 d'un lot de service `run_graph_owned` ; `stop`, `install`, `settings_changed` au nœud exclusif S3, avec un `ServiceContext` ; `trim` au nœud exclusif de S5, module après module, sans le monde ; `World::trim` aux nœuds parallèles de S5 (§3.7) |
| `frame.md` 4 : allumage et extinction acceptés à la frontière, exécutés au point de service qui suit | **acceptée** (§3.7) |
| `frame.md` 5 : le conducteur lit « anneau non vide ? » et ne poste le service que s'il y a quelque chose ; intervalle de vidage à vide qui s'allonge | **acceptée pour la première moitié ; la seconde est remplacée** : plus de minuteur ; l'écrivain qui remplit un anneau vide réveille le conducteur seulement si la boucle est au repos, par la valeur « réveil armé » que pose le conducteur (tour d'accord final, point 4 ; §3.5) : 0 réveil au repos, aucun pendant le jeu |
| `frame.md` §3.8 : `start` coupé en deux, pour qu'un module qui lit ses fichiers n'arrête pas sa piste | **acceptée** : `prepare` (tâche de fond, sans le monde) et `install` (nœud exclusif du lot de service, budget en fraction du pas) (§3.7, §4) |
| `frame.md` 6 : `FrameBuffer` par système, et par voie | **acceptée** (§6.1) |
| `frame.md` 7 : la façade crée le conducteur, lui donne l'attente de l'hôte, implémente `ServiceHooks` ; `engine.stop` passe par lui | **acceptée** (§3.7, étape 8) |
| `reglages.md` 1 : registre gelé avant les services du socle qui lisent leurs réglages ; avant, défauts déclarés | **acceptée** (§3.7, étapes 2 à 6) ; `declare` des modules se fait avant le gel, dans l'ordre du tri, sans worker |
| `reglages.md` 2 : ensemble `EngineCoreSettings` tenu par la façade pour la couche 0 | **acceptée** (§9) |
| `reglages.md` 3 : `settings_changed` sur `RunningModule` | **acceptée** (§4) ; il tourne au nœud exclusif S3 du lot de service, `trim` au nœud S5 (§3.7) |
| `reglages.md` 4 : le contexte de démarrage donne le registre en lecture ; `StartOutput` publie les ensembles ; `stop` les retire | **acceptée** (§4) : ce contexte est `PrepareContext` depuis que `start` est coupé en `prepare` et `install` |
| `reglages.md` 5 et 6 : faits du socle (système, architecture, puce, mémoire, page, profil, hôte) ; `HostProfile` et `HostKind` passés au `SettingsBuilder` | **acceptée** : la façade les réunit (la mémoire et la page par `read_machine_memory_facts`, les cœurs par `ordonnanceur.md`) |
| `reglages.md` (après la porte, 2026-11-17, §3.6) : quatre faits « dossiers de l'utilisateur », `os.user_config_dir`, `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir`, fournis par la façade avec les autres faits `os.*`, lus par la bibliothèque standard, sans `unsafe`, absents quand le système n'en donne pas | **acceptée** (§3.7, ordre de démarrage, étape 1) : la façade les lit une fois au démarrage et les passe au registre avec les autres faits du socle ; un dossier absent reste absent (chaque consommateur refuse d'écrire avec son propre code, comme `persist.no_data_dir` de `commandes.md`) ; `t3dd_command` peut retirer son repli dès L7 |
| `reglages.md` 6 (`0ccf7b2`) : deux faits mémoire de plus, `memory.allowed_bytes` (relue à l'intervalle de la pression) et `memory.pressure` (poussée au registre quand elle change, sans seconde lecture) ; toute règle « par Gio » lit `memory.allowed_bytes` ; `memory.pressure.simulate` et `setting.fact.simulate` ne font qu'une chose | **acceptée en entier** (§6.3, §6.4, §9) : `memory.pressure.simulate` est un alias de `setting.fact.simulate` sur `memory.pressure` ; une seule valeur simulée, dans `t3dd_alloc`. Écart dit : sous Windows, la limite d'objet de tâche n'est pas lue en P1 (aucune interface sûre), la mémoire permise y vaut la physique et `memory.status` le dit |
| `reglages.md` 8 (g) : `memory.cache_line_check` reçoit une origine | **retiré** (§9) : un contrôle d'une comparaison au démarrage n'a pas à s'éteindre |
| `reglages.md` 7 : la table « Réglages » à sa forme (sources, prises d'effet, réglages à clé, `id.session_seed` en session, `math.deterministic` au build) | **acceptée** (§9) ; « un rédacteur pour chacun » se lit dans la colonne « Portée » |
| `reglages.md` 8 et 9 : annuaire des modules pour les réglages ; comptage par thread | **acceptée** (§3.6, §10) |
| `commandes.md` 1 et 7 : erreurs, message sans allocation, `From<EngineError>` vers `CommandError` ; métadonnées et annuaire des modules | **acceptée** (§3.3, §3.6) ; la conversion vit chez `t3dd_command` |
| `commandes.md` 2 et 3 : identifiants (`IdSource`, `id.session_seed`, forme textuelle stable) ; `UtcTime`, `UtcClock` | **acceptée** (§3.3) |
| `commandes.md` 4 : journal (numéro posé par le service, lecture sans verrou partagé avec la frame, crochet du service pour `journal.record` et les trous) | **acceptée** (§3.5) ; « le retard d'un événement est celui du service (100 ms) » n'est plus vrai : pendant le jeu, un point de service ; au repos, un réveil immédiat |
| `commandes.md` 5 : arène de frame pour `CommandSender` | **tranché** (tour d'accord final, point 5) : les commandes envoyées par un système voyagent dans le `DeferredWriter` de `ecs.md`, avec la clé d'ordre des changements différés ; un système ne peut pas écrire un réglage (§6.1) ; file bornée, anneau, comptage par thread : acceptés |
| `commandes.md`, version en cours : `SequencedRing`, `BoundedQueue`, `SessionCounter` pour les numéros d'invocation par source, `ContentHash` | **acceptée** (§3.3, §3.4) |
| `ecs.md` (seconde passe, placement global affine) : `Mat3` (`f32`) à accesseurs publics, et le produit d'une `Mat3` par un décalage appliqué à une `WorldPosition` en `f64` | **acceptée** : `Mat3` stockée (`x_axis`, `y_axis`, `z_axis`, `from_cols_array`, `to_cols_array`) et `WorldPosition::offset_linear` (somme en `f64`) (§4) |
| `scene.md` 1 et 2 : forme textuelle de `StableId` ; bit de poids fort à 0 pour une graine tirée ou fixée, 1 pour une identité dérivée | **acceptée** (§3.3) |
| `scene.md` 3 : `t3dd_scene` sort du socle, module `scene` actif par défaut ; un moyen d'avoir un module en développement et absent d'un jeu livré | **acceptée** ; le mainteneur a confirmé le module au choix pris par défaut (question 1 de `scene.md`, DEC-108) ; le moyen est conçu ici (§3.2 : marque `only_in`, options `t3dd-development` et `t3dd-test` du jeu, DEC-113) ; la commande de préparation d'un jeu livré, qui choisit la sortie « test » ou « production », est à `application-native.md` (P7) |
| `scene.md` 4 : `scan_types`, liée par l'outil pour `project.module.suggest` | **acceptée, avec la précision de `scene.md` `35b7bf8`** (§3.10) : `scan_types(file: &[u8])` prend les octets ; `t3dd_project` lit le fichier et la lie |
| `ecs.md` `15dd586` : `Mat3` et `WorldPosition::offset_linear` ; plafond de son journal de structure lu sur `memory.allowed_bytes` ; noms de son API changés (`EntityHandle`…) | **acceptée** : le fait est fourni par `t3dd_alloc` (§6.3) ; le seul nom de `ecs.md` cité ici est passé à `EntityHandle` (§3.3) |
| `scene.md` 5 : `ContentHash` par morceaux | **acceptée** : `ContentHasher` (§3.4, §4) |
| `commandes.md` 6 : `ContentHash` pour l'empreinte du catalogue | **acceptée** |
| `commandes.md` `1a9ad54`, §13 : (1) `TrackId` au socle ; (2) `journal.clear` en `control`, une marque de lecture ; (3) `id.session_seed` au singulier ; (4) une métadonnée « allumer ou éteindre exige `admin` » ; (5) L0 porte `t3dd_link` et la section « Commands » ; (6) le lot d'outillage reçoit `dev.*`, `xtask catalog` et `call`, le portage de la mesure du temps de build, l'étape `command-parity` et la page `workspace-tools.md` ; copie gardée de tout fichier écrit | **toutes acceptées** : (1) `TrackId(u16)` dans `t3dd_base` (§3.3, §4) ; (2) §9 ; (3) et, par la même règle, `names.*` devient `name.*` (§9) ; (4) clé `switch-scope = "admin"` du manifeste, champ `switch_needs_admin` de `PresentModule` (§3.6, §4) ; (5) et (6) §14 ; copie gardée : les commandes `project.*` qui écrivent passent par `PersistCtx::replace_file` (§9) |

**Exigence pour `export-web.md` (P8b), DEC-122.** Le cœur ne garantit pas l'égalité au bit
près de ses maths avec celles du moteur web : il prend la forme la plus rapide mesurée. L'export
web dit, calcul par calcul, s'il convertit, recalcule ou vérifie, et avec quelle tolérance ; il
part des chiffres de Q-M2 (§3.11.3) : glam `f64` est identique à la bibliothèque du moteur web compilée en natif sur la machine de mesure pour M1, M2, M3, M6
et M9, et ne l'est pas pour M4-rotate, M4-slerp, M5, M8 et M10 ; l'identité avec la cible
WebAssembly reste à vérifier à l'export. Ce
que le cook (P4) en attend se dit dans `export-web.md`, pas ici.

**Risques.**

- La lecture de la pression par `sysctl` alloue à chaque lecture (lu dans la source de
  `sysctl` 0.7.1 ; **mesuré** : 4 allocations et 1 réallocation, 29 à 37 octets, 1,66 µs,
  `prep-memoire` Q-D2) : c'est un service hors du graphe de frame, publié (§12). La lecture sans allocation et l'empreinte resteront ouvertes tant qu'aucune
  crate-frontière des appels du système n'existe.
- La mise en ligne des enveloppes des maths : si `bench/maths-enveloppe` montre un coût, la
  méthode fautive est corrigée (forme, attribut) ; un amendement ne repasse à des types
  réexportés que pour elle, chiffres à l'appui.
- Sous Linux et Windows, les lectures de la machine sont conçues et testées par la CI, jamais
  mesurées ; sous Windows, la limite d'objet de tâche et, sur ARM, la ligne de cache ne se
  lisent pas sans `unsafe` (§6.3) : un jeu lancé dans un objet de tâche limité y verrait ses
  règles « par Gio » calculées sur la mémoire physique, jusqu'à la crate-frontière qui
  ajoutera cette lecture.
- Les chiffres par défaut marqués « à mesurer » (§9) se fixent sur `p1-simulation` ; ils
  changeront avec les vrais systèmes. Ceux qui dépendent du matériel sont des règles
  (DEC-105) ; seuls leurs facteurs se mesurent.
- **Les choix de `prep-memoire` ont été mesurés sur une machine chargée** (§12). Ceux qui
  tiennent à un écart d'un seul thread (horloge, hachage, arène, pools) ont des écarts
  interquartiles fins et des marges larges ; ceux qui tiennent à plusieurs threads (version de
  mimalloc, journal) reposent sur un repli de la règle, faute d'écart lisible. Une mesure sur
  machine calme, au rapport de P1, peut les déplacer : chacun se change en une ligne
  (§10, DEC-102).
- **La mémoire libérée ne retourne pas au système** tant que le complément 2 n'a pas désigné
  la voie retenue par la question 11 (a) (DEC-129) :
  mesuré, mimalloc 3 garde le Gio libéré au moins 5 s, et rien ne dit qu'il le rendra tant
  qu'aucune page ne se libère. Après une grosse scène déchargée, le jeu garde aux yeux du
  système la mémoire de son pic ; il la réutilise lui-même sans rien redemander au système.
- **L'étalonnage de `quanta`** au premier appel prend de 0,5 à 200 ms (constantes de sa
  source) : il tombe dans le démarrage, avant tout thread du moteur (§3.7), et `bench/demarrage`
  le publie ; s'il dépassait le budget de démarrage, la façade le lancerait en tâche de fond
  avant le premier usage du chronomètre d'un fil (`ThreadStopwatch`, seul à lire `quanta` hors du
  navigateur depuis l'amendement 3), par amendement.
- **Lectures d'horloge prévues par les autres designs** (amendement 3, DEC-228). Ils nomment
  `MonotonicClock`, qui reste juste partout puisqu'elle tient l'ordre entre fils ; seul le coût
  change (environ 17 ns au lieu de 1,3 ns). Aucun ne compare entre fils une lecture qu'il voulait
  rapide, hors du journal (§3.5). Deux usages mesurent une durée sur un seul fil et pourraient
  prendre `ThreadStopwatch` par un amendement de leur design, s'ils le veulent : la rotation avant
  sommeil d'`ordonnanceur.md` (une lecture toutes les 64 itérations : 16 ns de plus par 64
  itérations) et sa boucle témoin (`run_probe_loop`, une durée sur un fil). Tout ce qui mesure un
  réveil (un fil réveille, un autre lit l'heure) compare deux fils et garde `MonotonicClock` ; avec
  `quanta`, il aurait pu se tromper de quelques centaines de nanosecondes sur une mesure de
  l'ordre de la microseconde. Le conducteur de `frame.md` (une lecture par cycle, instant de l'image
  publié à d'autres fils) garde `MonotonicClock`. Rien n'oblige à changer : c'est un gain possible,
  pas un défaut.
- **`rustc-hash` n'a pas de graine** : une table de `FastMap` dont les clés viendraient, par
  erreur, de l'extérieur pourrait être ralentie par des clés choisies. La revue de conformité
  vérifie que les tables dont les clés viennent d'une requête ou d'un fichier sont des
  `SeededMap`, et celles qui reçoivent des requêtes du réseau des tables à SipHash (§3.4).
  `foldhash` lui-même ne prétend pas résister à un attaquant interactif : sa graine rend
  l'attaque plus difficile, pas impossible.
- **`cap` coûte 1,6 à 1,8 µs par allocation à 8 threads** (Q-E1) : la garde globale de C-2 se
  lit sur le nombre d'allocations, jamais sur le temps des frames du binaire de comptage.

**Questions pour le mainteneur** (recommandation en premier ; pour chacune, ce que le choix
change pour l'auteur d'un jeu). **Les seize sont tranchées** ; elles restent ici avec leur
réponse, pour la trace. Les questions 17 et 18, nées de la préparation de la validation, sont
tranchées aussi (DEC-224, au début du §13) : **il ne reste aucune question au mainteneur** :

1. **La bibliothèque de maths de Trillion3D.** Son manifeste déclare une licence
   « non commerciale » (`PolyForm-Noncommercial-1.0.0`), que la liste blanche refuse, et elle
   vit hors de ce dépôt. *Pour l'auteur d'un jeu* : c'est elle qui garantit qu'un jeu exporté
   vers le web calcule exactement comme dans le moteur natif. Si le banc des maths la garde
   pour ce rôle : (a) **recommandé** : vous la publiez sous une licence permissive (MIT ou
   Apache-2.0), à une version fixée, et seul le module de maths en dépend ; (b) vous la versez
   dans ce dépôt comme une partie du moteur, sous nos noms et nos règles ; (c) on s'en passe et
   on réécrit chez nous le calcul identique au web.

   **Réponse du mainteneur (2026-11-17, DEC-109)** : (b). Si le banc des maths la garde, il
   la verse dans ce dépôt, dans `t3dd_math`, sous nos noms et nos règles, chaque emprunt relu
   et rien de ce qu'elle tient d'Unreal ; elle n'est ni publiée sous licence libre ni prise
   en dépendance.

   **Remplacée par DEC-122 (2026-11-17, sur les résultats de `prep-maths`)** : rien n'est
   versé. Le cœur prend, calcul par calcul, la forme la plus rapide mesurée ; seules quatre
   méthodes de la bibliothèque, plus rapides hors du bruit, sont réécrites sous nos noms
   (§3.11.4, « Les méthodes réécrites ») ; l'égalité avec le web se traite à l'export
   (exigence ci-dessus). Plus rien n'est à reposer sur ce point, ni sur la licence de fdlibm.
2. **« On doit être intelligent »** (DEC-101). *Pour l'auteur d'un jeu* : le moteur lui dit
   quels modules il peut retirer pour un jeu plus léger, et lequel ajouter quand une scène en
   a besoin. (a) **recommandé** : les deux ; (b) seulement le module manquant, au chargement
   d'une scène ; (c) rien de plus que le jeu par défaut.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Le moteur conseille dans les deux
   sens : retirer un module qui ne sert pas, ajouter celui qui manque (§3.10).
3. **Comment un projet choisit ses modules.** *Pour l'auteur d'un jeu* : avec (a), ajouter un
   module, c'est une commande, et le moteur n'a pas à être recompilé ; avec (b), c'est cocher
   une option du moteur, qui se recompile à chaque changement. (a) **recommandé** : le jeu
   dépend des modules qu'il choisit, par une liste que l'outil `t3dd` génère ; (b) une option
   par module dans le moteur.

   **Réponse du mainteneur (2026-11-17, DEC-110)** : (a), et dans l'éditeur, une fenêtre qui
   liste les modules avec un interrupteur chacun. Derrière elle, la liste générée par
   l'outil, sans recompiler le moteur ; chaque clic est une commande (§3.6, §9 « Dans
   l'éditeur »).
4. **Quatre parties de plus dans le socle et l'outillage.** *Pour l'auteur d'un jeu* : rien ne
   change dans ce qu'il écrit ; avec (a), une modification du cœur du moteur se recompile plus
   vite. (a) **recommandé** : les accepter ; (b) tout regrouper.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Les quatre crates sont acceptées :
   `t3dd_collections`, `t3dd_journal`, `t3dd_module`, `t3dd_project`.
5. **Les temps de compilation promis.** *Pour l'auteur d'un jeu* : c'est l'attente entre une
   modification et un moteur prêt à relancer. (a) **recommandé** : moteur complet en moins de
   90 s, cœur en moins de 20 s, une partie isolée en moins de 5 s, corrigés au rapport de P1
   sur la première mesure ; (b) n'en promettre qu'après la mesure.

   **Réponse du mainteneur (2026-11-17, DEC-111)** : (b). Aucun temps n'est promis avant
   d'être mesuré ; l'objectif est « le plus rapide possible ». Les seuils se fixent au
   rapport de P1, après la première mesure, et lui sont soumis ; C-1 reste le critère du
   brief (§12).
6. **Les modules pris par défaut dans un nouveau projet.** *Pour l'auteur d'un jeu* : c'est
   ce qu'il a sans rien faire ; il retire ce dont il n'a pas besoin. (a) **recommandé** :
   fenêtre, entrées, carte graphique, shaders, rendu, géométrie, matériaux, éclairage,
   mise à l'échelle de l'image, niveaux de rendu, ombres, ciel, image finale, assets,
   lecture des fichiers, chargement progressif, physique, animation, son, interface des jeux,
   code de jeu et le pilotage par un outil (`link`) ; laissés de côté, avec la raison :

   | Laissé hors du défaut | Raison |
   |-----------------------|--------|
   | lumière indirecte | le plus coûteux pour la carte graphique ; votre exemple d'un projet qui ne l'embarque pas ; s'ajoute d'une commande |
   | géométrie virtualisée | ne paie que pour des scènes très denses ; lourde en mémoire et en compilation |
   | ombres virtuelles | va avec la géométrie virtualisée ; les ombres classiques sont dans le défaut |
   | texturing virtuel | ne paie que pour des textures plus grandes que la mémoire |
   | monde découpé en zones | ne sert qu'aux mondes plus grands que ce qui tient en mémoire |
   | réseau | seulement pour un jeu en réseau |
   | code de jeu isolé (WebAssembly) | seulement pour des modifications de joueurs ; l'export web a son propre chemin |
   | rechargement à chaud | outil de développement, jamais dans un jeu livré |

   (b) la même chose, avec la lumière indirecte prise par défaut (l'image est plus belle sans
   réglage, au prix de la carte graphique) ; (c) un jeu minimal où l'auteur ajoute tout.

   **Réponse du mainteneur (2026-11-17, DEC-112)** : (b). La liste conseillée, plus la
   lumière indirecte active par défaut ; l'auteur la retire s'il n'en veut pas. Jusqu'à son
   arrivée en P10, c'est la table de §3.2 qui la nomme.
7. **Lecture de DEC-102** (par l'agent qui conduit le chantier). *En mots simples* : on choisit
   une bibliothèque d'abord parce qu'elle sait faire tout ce dont le moteur aura besoin,
   ensuite parce qu'elle est la plus rapide, et on l'enferme derrière nos propres types pour
   pouvoir en changer sans toucher au reste. (a) **recommandé** : confirmer ; (b) préciser.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Lecture confirmée : capable
   d'abord, puis rapide, toujours derrière nos types.
8. **Être prévenu de la mémoire qui manque** (DEC-105, réveils au repos). *Pour l'auteur d'un
   jeu* : quand l'ordinateur manque de mémoire, le moteur libère ce qu'il garde en réserve. Il
   le découvre en regardant toutes les 1 à 10 secondes au repos (environ un réveil toutes les
   10 secondes, imperceptible), ou en étant prévenu par le système (aucun réveil), ce qui
   demande une petite partie écrite avec le mot « non sûr » de Rust. (a) **recommandé** :
   regarder (aucune partie « non sûre » n'est nécessaire, DEC-083) ; (b) être prévenu, par une
   crate-frontière dédiée à ce seul appel.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Le moteur regarde lui-même la
   pression mémoire, sans aucun `unsafe` (§6.4).

9. **Un module présent pendant le développement, absent du jeu livré** (par exemple le
   document de scène, si un jeu livré ne charge que des données préparées : question 1 de
   `scene.md`). *Pour l'auteur d'un jeu* : il marque un module « seulement en
   développement » d'une commande ; le jeu qu'il livre ne le contient pas, et le moteur le
   prouve. (a) **recommandé** : une marque par module dans le projet, que l'outil applique
   à chaque build (§3.2) ; (b) pas de module « seulement en développement » : un module
   pris l'est partout.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : (a). Une marque par module, posée par
   commande.

   *Conçu ici pour servir DEC-113* (pas une réponse du mainteneur) : la marque prend une
   troisième valeur, `test`, pour ce qui reste en sortie « test » et part en sortie
   « production », comme le pilotage et les explications des commandes (§3.2). La lecture de
   « ajuster module par module » (changer la marque dans le projet) est celle des
   architectes, confirmée par le mainteneur (DEC-224, question 17 (a)).

**Après la mesure de `prep-memoire`** (§12, « Résultats de `prep-memoire` »). La question
conditionnelle sur l'allocateur du système (Q-A1) ne se pose pas : mimalloc est nettement plus
rapide. Trois questions sont nées de la mesure ; **le mainteneur y a répondu le 2026-11-18
(DEC-129, et la règle générale DEC-130)**, réponses sous chaque question : mimalloc 3 gardé et
remesuré (question 10), les voies sûres du retour de la mémoire mesurées d'abord (question 11),
notre pool à plat gardé et corrigé là où `slotmap` est plus rapide (question 12).

10. **Quelle version de l'allocateur de mémoire** (Q-A2). L'allocateur est la partie qui donne
    de la mémoire au moteur et la reprend. Mesuré, sur un ordinateur occupé par d'autres
    programmes : sa version 3 est de 19 à 25 % plus rapide pour les toutes petites demandes
    (quelques dizaines d'octets, la taille d'un petit objet) quand un ou quatre cœurs du
    processeur travaillent ; sa version 2 est 5 fois plus rapide pour des demandes d'environ
    mille octets faites par huit cœurs à la fois, et cet écart grandit avec le nombre de cœurs.
    Une autre mesure que la règle demandait (un morceau de mémoire pris par un cœur et rendu
    par un autre) n'a rien pu dire, à cause de l'ordinateur occupé ; la règle dit donc « la
    3 ». Pour comparaison, un autre allocateur, snmalloc, fait aussi bien que la meilleure des
    deux pour les demandes jusqu'à mille octets et rend la mémoire tout de suite, mais il est
    2,3 à 2,8 fois plus lent pour les grandes zones de mémoire qui grossissent (jusqu'à 64
    millions d'octets), justement parce qu'il rend et redemande sans cesse ; et il n'est pas
    dans la liste des outils imposés.
    (a) **recommandé** — garder la 3 pour l'instant, et refaire la mesure des deux versions
    sur un ordinateur au calme, avec les essais qui disent d'où vient l'écart. Pour que les
    résultats mêlés ne laissent pas de doute, la façon de conclure est écrite avant : on fait
    la moyenne des écarts lisibles sur toutes les tailles mesurées, chaque taille comptant
    pareil (un écart trop petit pour se lire compte pour zéro) ; la 2 remplace la 3 si elle
    gagne en moyenne, au-delà de l'incertitude de mesure, sur l'ensemble des cas (un seul cœur
    qui prend et rend, et un cœur qui prend et un autre qui rend) — *la question posée disait
    « au moins 10 % » ; réécrit selon DEC-130 : tout gain lisible compte*. Changer de version
    est une ligne ;
    (b) passer à la 2 tout de suite, sur la mesure d'aujourd'hui ;
    (c) étudier snmalloc comme allocateur du moteur : une mesure de plus (le temps qu'il
    ajoute à la compilation, une mesure au calme), puis un changement de la liste imposée, que
    vous accepteriez ou non.
    *Pour l'auteur d'un jeu :* avec (a), rien ne change aujourd'hui ; si la 2 gagne, le moteur
    passe moins de temps à demander de la mémoire quand plusieurs cœurs en demandent à la fois
    (lors d'un chargement, par exemple : c'est une supposition, pas encore mesurée sur un vrai
    chargement).

    **Réponse du mainteneur (2026-11-18, DEC-129)** : (a). La version 3 reste ; les deux
    versions se remesurent au calme (complément 1 de la demande), et la règle de combinaison
    se lit avec DEC-130 : la 2 remplace la 3 dès qu'elle gagne au-delà du bruit en moyenne sur
    les douze cas de A1 et A2 à 8 threads, sans rendre la mémoire moins vite (§12, « Où une
    règle ne s'applique pas proprement », Q-A2).
11. **Rendre à l'ordinateur la mémoire que le jeu n'utilise plus** (Q-A3). Mesuré : quand le
    moteur libère environ un milliard d'octets, l'allocateur n'en rend rien à l'ordinateur,
    même 5 secondes plus tard. Il garde cette mémoire pour la redonner au jeu, et ne la rend
    que lorsqu'une grande zone se libère encore plus tard, ce qui peut ne jamais arriver dans
    un jeu qui, en pleine partie, ne demande plus de mémoire. Le retour peut se provoquer de
    plusieurs façons ; aucune n'est encore mesurée. Le moment où il se fait est un réglage :
    après un vidage des réserves du moteur (`memory.trim`), quand l'ordinateur manque de
    mémoire, et, si vous le voulez, quand le jeu se met au repos parce que rien ne bouge.
    (a) **recommandé** — mesurer d'abord les deux façons qui n'ajoutent ni bibliothèque
    nouvelle ni code que Rust ne sait pas vérifier, et prendre celle qui rend au moins 90 % de
    la mémoire libérée en une seconde et demie sans ralentir le reste : soit demander à
    l'allocateur, dès le lancement du jeu, de rendre sans attendre (un réglage de
    l'allocateur, posé par le programme qui lance le jeu ; le risque mesuré ailleurs est qu'il
    ralentisse les grandes demandes de mémoire, comme snmalloc), soit un « coup de pouce »
    (prendre puis rendre une grande zone une seconde après, pour réveiller l'allocateur). C'est
    la voie la plus sûre : rien n'est pris sans mesure, et rien n'échappe aux vérifications de
    Rust. En attendant, rien n'est forcé ;
    (b) si les deux échouent : appeler directement la fonction de l'allocateur qui rend la
    mémoire, au moment choisi. Elle n'existe qu'en langage C : il faut une toute petite partie
    du code, écrite chez nous, que Rust ne peut pas vérifier (une ligne, justifiée par écrit,
    comme le veulent nos règles) ;
    (c) prendre une petite bibliothèque, `brk_alloc`, qui fait ce même appel pour nous ; elle
    est récente (octobre 2026), peu utilisée, faite pour un autre projet, et pas encore
    vérifiée (ses licences, ce qu'elle tire avec elle) : seulement après cette vérification ;
    (d) ne rien forcer : le jeu garde la mémoire de son plus haut niveau et la réutilise ;
    seuls les autres programmes la voient prise.
    *Pour l'auteur d'un jeu :* avec (a), (b) ou (c), après le déchargement d'un gros niveau, la
    mémoire du jeu redescend dans le Moniteur d'activité et les autres programmes la
    récupèrent (la mesure dira en combien de temps) ; avec (d), elle reste comptée au jeu
    jusqu'à sa fermeture.

    **Réponse du mainteneur (2026-11-18, DEC-129)** : (a). D'abord les deux voies sans
    bibliothèque nouvelle ni `unsafe` — le délai de purge à zéro posé au lancement, et le coup
    de pouce —, mesurées par le complément 2 de la demande (Q-A3 bis) ; la première qui rend au
    moins 90 % de la mémoire libérée en 1,5 s sans ralentir le reste est prise (§6.4, §9). En
    attendant, rien n'est forcé. Si aucune ne convient, la question revient avec les chiffres.
12. **Comment ranger les objets d'un pool « à plat »** (Q-C1). Un pool range des objets du
    moteur et les retrouve par un numéro. Par défaut, il les range par blocs, ce qui le laisse
    grandir sans à-coup. La mesure fait d'une forme « à plat », plus rapide à lire quand le
    pool est petit, un choix possible par pool (Q-C2). Pour cette forme, la règle disait : la
    nôtre si elle est aussi rapide que la bibliothèque `slotmap` à lire et à parcourir, sinon
    `slotmap`. Résultat : retrouver un objet par son numéro va aussi vite avec la nôtre, sauf
    dans trois cas sur neuf, pour de gros objets, où elle est un tiers plus lente (dont un
    petit pool) ; quand le numéro est périmé (l'objet a été retiré et sa place reprise),
    `slotmap` répond plus vite dans 8 cas sur 9, de 1,2 à 2 fois ; mais la nôtre passe sur
    tous les objets d'un pool 1,2 à 7,7 fois plus vite, partout.
    (a) **recommandé** — garder la nôtre, en Rust sûr, et chercher, dans la partie du travail
    consacrée à la mémoire, d'où vient l'écart quand on retrouve un objet ; une mesure dédiée
    la compare ensuite à `slotmap` : si un écart lisible reste (la question posée disait
    « au-delà de 10 % » ; réécrit selon DEC-130 : tout écart lisible compte), il se corrige
    encore, par une modification écrite du plan s'il le faut ;
    (b) la lettre de la règle : `slotmap` sous la forme à plat (ce que ce design écrit en
    attendant) ;
    (c) la variante « dense » de `slotmap` : la plus rapide pour passer sur tous les objets,
    mais 2 à 9 fois plus lente pour en retirer un.
    *Pour l'auteur d'un jeu :* rien à faire dans aucun cas ; avec (a), ce qui passe sur tous
    les objets d'un pool (par exemple mettre à jour toutes les entités d'un type) va plus vite ;
    avec (b), retrouver un objet par son numéro va un peu plus vite dans les cas mesurés.

    **Réponse du mainteneur (2026-11-18, DEC-129)** : aucune des options telle quelle, mais la
    règle « toujours ce qui rend le moteur le plus rapide ; il n'y a pas de petit gain, tout est
    bon à prendre » (d'où DEC-130). Notre pool « à plat » reste, puisqu'il passe sur tous les
    objets 1,2 à 7,7 fois plus vite ; ses retards lisibles face à `slotmap` (lecture de gros
    objets, numéro périmé) se corrigent, en reprenant au besoin l'idée de `slotmap` ; puis
    `bench/pool` (L9) les compare : il ne doit rester aucune opération plus lente que `slotmap`
    au-delà du bruit (§6.2, §12). `slotmap` n'entre pas dans le moteur (§10).

**Née de DEC-136** (le 2026-11-18, en reportant la décision dans les sept designs) :

13. **Le module réseau est-il pris par défaut dans un nouveau projet ?** (§3.12). DEC-136 dit
    « tout est multijoueur par défaut, et on peut le désactiver » ; la liste des modules d'un
    nouveau projet (DEC-112) ne le nomme pas encore, puisque le module n'existe qu'en P9.
    *Pour l'auteur d'un jeu* : avec (a), un nouveau projet sait déjà jouer à plusieurs, et
    l'auteur d'un jeu solo retire le module d'un clic (le moteur le lui conseille s'il ne
    s'en sert pas) ; avec (b), il l'ajoute quand il veut du multijoueur ; dans les deux cas,
    la logique du jeu est la même et un jeu solo livré ne contient rien du réseau.
    (a) **recommandé** — `net` pris par défaut, `server` (le serveur dédié, P9b) non pris ;
    `project.module.suggest` signale un `net` qui ne sert pas ;
    (b) ni `net` ni `server` pris par défaut ; `project.module.suggest` propose `net` dès
    qu'une commande ou un type du réseau apparaît dans le projet ;
    (c) les deux pris par défaut.

    *Réponse du mainteneur, 2026-11-18 (DEC-147)* : (a). Un nouveau projet prend `net`, pas
    `server` ; le moteur conseille de retirer `net` à un jeu qui ne s'en sert pas. Reporté au
    §3.2 (table des modules par défaut) et au §3.12.

**Écart dit, jusqu'à `core-L6b`** (amendement 25 points 202 et 216) : le nœud S3 n'écrit pas les capacités. `engine.info`, `host.describe` et la porte voient l'ensemble de départ ; une capacité retenue en marche y est encore dite présente, et le module répond lui-même par son code. Fin : `core-L6b`, qui écrit l'appel de `Registry::set_capabilities` une fois `commandes-L15` fusionné.

## 14. Découpage en lots

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L0 inscription | **amendement DEC-226** : L0 n'inscrit plus les six crates de P1 absentes de `tools/crates.tsv` (`t3dd_collections`, `t3dd_journal`, `t3dd_module`, `t3dd_project`, `t3dd_link`, `t3dd_settings_macros`) ; chacune est inscrite par le lot qui la crée (L4, L5, L6, L8 ; `commandes-L3` ; `reglages-L2`), dans le commit qui la crée, car `cargo xtask crate-graph` refuse une ligne sans crate derrière ; dans `[workspace.dependencies]`, les clés de ce design et de `commandes.md` (versions de leurs §10), `serde` comprise, en **remplaçant** celles déjà présentes (`serde`, `clap`, `rmcp`, `schemars`) ; **seconde passe** : la version de `mimalloc` qui embarque la dernière 3.x (DEC-154), `memmap2` 0.9.12, `bytemuck` avec `derive` ; pour `commandes.md` (section « Commands ») : `rmcp = "=3.11.0"`, `uds_windows` (cible Windows seulement), `clap_complete = "=4.6.12"` avec l'option `unstable-dynamic` ; `arc-swap` 1.9.5 n'entre pas dans le workspace (banc seulement) ; **troisième passe (DEC-204, T-BUILD-1 amendé)** : le profil `[profile.game-release]` (`inherits = "release"`, `panic = "unwind"`) et le profil `[profile.web-release]` (`inherits = "release"`, `panic = "abort"`), décrits par `workspace.md` §15.18 ; **passe de cohérence (2026-11-19)** : la description de la ligne `t3dd_base` de `tools/crates.tsv` corrigée — elle dit aujourd'hui « errors and the log », or le journal est dans `t3dd_journal` (§3.1, §3.8) ; elle devient « handles, ids, time, errors, module names and hosts » — puis la carte régénérée | dans `tools/crates.tsv`, la seule description de la ligne `t3dd_base` ; `docs/architecture/crates.md`, régénéré par `tools/gen-carte-crates.sh` pour cette seule description ; les sections « Foundation » et « Commands » de `[workspace.dependencies]` du `Cargo.toml` racine, et les seules tables `[profile.game-release]` et `[profile.web-release]` (troisième passe) | `core.md` **et** `commandes.md` validés ; le lot `lot/P1-toolchain-1-100` fusionné (DEC-118) ; fait par un implémenteur, avant les autres | résolution et `cargo-deny` refaits avec Rust 1.100, versions de §10 corrigées si la résolution change ; ni `slotmap` (question 12, DEC-129) ni aucune dépendance pour le retour au système (question 11 (a) : voies sans dépendance nouvelle) ; `stats_alloc` n'y entre pas (Q-E1) ; `tools/check.sh` passe |
| L0b dépendances de P1 | **seul auteur, pour P1, de ce qui reste de `[workspace.dependencies]`** : les clés de `ordonnanceur.md`, `ecs.md`, `frame.md`, `reglages.md` et `scene.md` (leurs §10), une seule fois chacune — `syn`, `quote`, `proc-macro2`, `toml_edit`, `atomic_refcell`… comprises, et les épinglages que `scene.md` demande (`toml_parser`, `toml_writer` sur les versions que tire `toml_edit`) ; **amendement 2** : la clé `libm = { version = "0.2.16", default-features = false }` dans la section « Foundation » (§10), et le retrait des clés `joltc-sys` et `kira` de la pile imposée, qu'aucun design ne cite et que DEC-175 et DEC-185 ont écartées (`workspace.md`, amendement 2) ; si L0b est déjà fusionné quand l'amendement est validé, une reprise du même lot le fait, seule à écrire dans cette table ; aucun autre lot, ni l'agent qui conduit, n'écrit dans cette table pendant P1 | une section par design de `[workspace.dependencies]` du `Cargo.toml` racine (« Scheduler », « ECS », « Frame », « Settings », « Scene ») ; amendement 2 : la ligne `libm` de « Foundation », les lignes `joltc-sys` et `kira` de la pile imposée et leurs commentaires | L0 ; **les sept designs de P1 validés** | résolution et `cargo-deny` refaits ; aucune clé écrite deux fois ; `tools/check.sh` passe |
| L1 base | handles et leur forme textuelle, `StableId`, `IdSource`, temps, `MonotonicClock` sur `std::time::Instant` et `ThreadStopwatch` sur `quanta` (Q-D1 revue, **amendement 3**, DEC-228 : §3.3, §4 ; `MonotonicClock` sur `quanta` dans le navigateur seulement, §3.16 point 8) et `UtcClock`, `TickIndex`, `TrackId`, `ModuleName` (DEC-136 : le nom d'un module, celui de l'annuaire) ; **passe de cohérence (2026-11-19)** : `HostKind`, `HostProfile`, `HostSet` et `KnownModule`, formes de donnée sans comportement (§4), que `t3dd_command`, `t3dd_settings`, `t3dd_module` et `t3dd_engine` reçoivent d'ici ; `PlayerId` et ses deux valeurs réservées (DEC-136, §3.12), erreurs, `EncodedArgs` et `ErrorMessage` ; **seconde passe (DEC-181, §3.13)** : `Rate`, `RationalTime`, `Timecode` et `TimecodeFormat`, `WallTime` et `WallClock`, `ColorSpace`, `NameKey`, `PhotometricUnit`, `AssetId` (T-IO-3), leurs formes textuelles et leurs codes d'erreur ; **amendement 2** : `EncodedArgs` (12 places) et `MessageArgs` (6 places), `ArgWriter`, `ArgsView`, `EncodeArg`, `write_formatted`, `MessageTemplate` et `message!` (noms vérifiés par une assertion constante), `ErrorMessage` (`Encoded`, `Built`), `EngineError` en quatre champs, `FieldPath` et `FIELD_PATH_BYTES` (§3.3) ; tests `engine_error_fits_under_the_large_error_threshold`, `encoded_args_roundtrip_every_kind`, `text_arg_cut_at_char_boundary`, `field_path_capacity_and_text`, le test de compilation des noms d'un gabarit ; `TransferCurve` y reste, seul nom des courbes (§3.13) | `crates/t3dd_base/**` | L0 (les réponses de `prep-temps-rationnel` ne bloquent plus le lot, DEC-223 : il code les défauts des points C-M1 et C-M2 du §13, qu'un amendement revoit après la mesure, sans toucher à l'interface ; l'inverse corrigé de §3.13 ne dépend d'aucune mesure) | tests de §12 propres à la crate ; **aucune dépendance du moteur, une seule dépendance tierce : `quanta`** ; test : l'horloge ne recule jamais sur plusieurs threads (`monotonic_clock_never_goes_back_across_threads`, sur `MonotonicClock`) ; **amendement 3** : `thread_stopwatch_never_goes_back_on_one_thread` et les deux tests de compilation qui refusent de passer ou de partager un `ThreadStopwatch` à un autre fil ; seconde passe : `rate_instants_exact_over_a_day` (avec l'inverse corrigé, DEC-223), `rate_text_roundtrip`, `rate_decimal_refused_with_hint`, `rate_period_under_ns_refused`, `rational_time_compares_across_rates`, `timecode_drop_frame_roundtrip`, `timecode_skipped_number_refused`, `wall_time_sample_brackets_monotonic`, `color_space_and_units_text_stable`, `asset_id_text_roundtrip`, `name_key_grammar_and_bounds` ; troisième passe : `ExtensionApiVersion`, `ExtensionApiRange`, `ExtensionTrust`, `extension_types_text_stable` |
| L2 maths | nos types (stockés et enveloppes sur glam), projections, volumes et intersections, couleurs, suites, séries (`wide` pour M1 `f32` et `f64`, M5 `f32`, M6 `f32`, M7 `f32`, M8 `f32` et `f64`, M9, DEC-123 ; glam AoS ailleurs ; et la rotation M4-rotate en série, `f32x4` et `f64x2`, mesurée par `prep-maths-rotation.json`) ; **les quatre méthodes réécrites** (DEC-122, §3.11.4, « Les méthodes réécrites ») : rotation par un quaternion (`f32`, `f64`), test rayon contre boîte, marge sphère contre frustum et normalisation en `f32`, écrites chez nous sous nos noms, sur nos types, sans code de Trillion3D ; slerp et interpolation sur glam ; ni voie exacte ni valeurs de référence du web ; rien d'`ultraviolet` ; DEC-136 : la fonction aléatoire à compteur des « suites à graine » (`ecs.md` §3.17) et, sous l'option `deterministic`, ce que §3.12 lui fait garantir (transcendantes portables, aucune fusion implicite, ordre fixe des réductions des séries) ; **amendement 2** : `color::ColorCurve` retirée, `color` réexporte `t3dd_base::TransferCurve` et lui donne ses calculs (`TransferMath`) ; dépendance à `t3dd_base` ; sous `deterministic`, la crate `libm` (option `libm` de glam et appels directs) au lieu des fonctions écrites à la main, qui sont retirées ; le repère et la projection de §3.11.2 ; tests `projection_convention_holds`, `deterministic_transcendentals_error_published` | `crates/t3dd_math/**` | L0 ; réponses de `prep-maths` (reçues, §3.11.3) ; **amendement 2** : L1 (`TransferCurve`) ; la clé `libm` écrite par L0b | règles de §3.11 ; tests d'exactitude propres à nos fonctions ; `bench/maths-enveloppe` dans le bruit pour les enveloppes, et chaque méthode réécrite gardée seulement si `bench/maths-enveloppe` (L9) la mesure plus rapide que glam hors du bruit (DEC-103), sinon glam (DEC-122 ; §12) ; la relecture de conformité vérifie qu'aucune méthode réécrite ne reprend un code, un nom ou un commentaire de Trillion3D, ni rien qu'elle tiendrait d'Unreal (DEC-071) ; aucune dépendance vers `trillion3d-math` ; DEC-136 : `deterministic_values_match_fixture` (valeurs figées dans `crates/t3dd_math/tests/fixtures/`, jouées par la CI sur les trois systèmes, donc en x86-64 et en aarch64) et `counter_random_matches_fixture` ; **seconde passe (T-CPU-13)** : largeur des lots figée, `mul_add` des séries interdit sous l'option, test `deterministic_has_no_mul_add` ; **troisième passe** : `WorldAffine` et `camera_relative` (`camera_relative_error_bounded`), le module `draw` (Philox 4×32-10 ; `counter_random_matches_fixture` sur les valeurs publiées, `counter_draw_order_independent`) |
| L3 mémoire | allocateur global (mimalloc 3, Q-A2 et DEC-129 ; le retour au système par la voie que le complément 2 retient, question 11 (a)), `WorkerArena` et `TaskScratch` (bumpalo, Q-B1), `FrameBuffer`, `Pool` par blocs et sa forme à plat au choix (`PoolLayout`, Q-C2 ; les deux à nous, DEC-129 ; les retards lisibles de lecture face à `slotmap` corrigés en reprenant au besoin son idée de génération qui dit l'occupation, §6.2), étiquettes, lectures de la machine (§6.3), pression et sa simulation, option `counting` (`cap`, Q-E1) ; **amendement 2 (DEC-148)** : au manifeste de `t3dd_alloc`, `sysctl` sous `cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos", target_os = "visionos"))`, `page_size` et `sysinfo` sous `cfg(any(target_os = "linux", target_os = "android", target_os = "windows"))`, et les mêmes `cfg` dans le code de lecture (§6.3) | `crates/t3dd_alloc/**` | L1 ; réponses de `prep-memoire` (reçues, §12) ; réponses aux questions 10 à 12 (reçues, DEC-129) ; **le complément 2 ne bloque plus le lot** (DEC-223) : L3 écrit les deux voies du retour au système derrière leurs réglages, aux défauts du point C-M4 du §13 (`memory.release.on = never` : rien n'est forcé), et la mesure ne changera que des valeurs ; de même la version de mimalloc (C-M3) et les tampons directs (C-M6) | tests de §12 propres à la crate ; test de compilation qui doit échouer (E0521) ; test du vidage qui lit l'empreinte par `/usr/bin/footprint` sous macOS ; test : la forme à plat refuse toute croissance (`Refuse` imposé) ; lectures testées sur la CI des trois systèmes ; **seconde passe (§6.7)** : `memory.allocator` et la macro par cible (DEC-153), `DirectBuffer` sur `memmap2` (T-CPU-9, gardé selon B3), `memory.prefault` (T-CPU-10), `memory.huge_pages` (T-CPU-7), tests `rules_hold_on_4_16_64_kib_pages` et `huge_page_advice_reported` (T-CPU-16) ; **troisième passe** : faits `memory.returns_to_system` et `device.class`, `memory.budget_bytes` et `memory.budget.class_cap_bytes`, refus du rendu au système où il n'existe pas ; `memory_budget_follows_device_class`, `allocator_trim_refused_where_memory_never_shrinks` |
| L4 collections | la crate entière, manifeste compris : `FastMap` (`rustc-hash`, Q-F1), `SeededMap` (`foldhash` à graine, §3.4 ; la table d'internement des noms en est une), noms internés et `find_name`, `BoundedQueue`, `SpscRing`, `SequencedRing`, `InlineVec`, `BitSet`, `ContentHash` ; **DEC-226** : la ligne `t3dd_collections` de `tools/crates.tsv` (texte ci-dessous) et la carte régénérée, dans le commit qui crée la crate | `crates/t3dd_collections/**` ; dans `tools/crates.tsv`, la seule ligne `t3dd_collections` ; `docs/architecture/crates.md` (régénéré) | L0, L1, L3 | tests ; lecteurs concurrents et test `loom` de `SequencedRing` ; zéro allocation des files ; seconde passe : `spsc_ring_never_waits_nor_allocates` (la file du fil du son, étude `etude-audio.md`) ; troisième passe : `spsc_round_trip_returns_ownership` |
| L5 journal | la crate entière, manifeste compris : `journal!`, anneaux par thread, service, historique numéroté, lecture, réveil armé (§3.5) ; **DEC-226** : la ligne `t3dd_journal` de `tools/crates.tsv` (texte ci-dessous) et la carte régénérée, dans le commit qui crée la crate ; **amendement 2** : le site porte son rang, donné par le service au premier rangement ; l'enregistrement de l'écrivain garde la référence du site, celui de l'historique son rang (16 mots) ; 12 places d'arguments ; test `journal_history_resolves_site_by_rank` ; **amendement 3** (DEC-228, §3.5) : l'instant d'un enregistrement retenu est lu par `MonotonicClock::now` (environ 17 ns), dans la branche prise seulement ; jamais par `ThreadStopwatch` ni par `quanta` ; l'horloge donnée par `set_clock` ; tests `journal_merge_keeps_cross_thread_order`, `journal_clock_set_once` | `crates/t3dd_journal/**` ; dans `tools/crates.tsv`, la seule ligne `t3dd_journal` ; `docs/architecture/crates.md` (régénéré) | L4 | test « journal sans allocation » ; seconde passe : le sujet facultatif d'un enregistrement (§3.5), `journal_subject_roundtrip` ; le banc `bench/journal` est à L9 |
| L6 modules | la crate entière, manifeste compris : `PresentModule` (avec ses hôtes, DEC-136 ; `KnownModule`, `HostSet` et les deux types d'hôte sont à L1, passe de cohérence), `ModuleDefinition`, déclarations, tri, démarrage en parallèle à sorties privées, allumage, état et historique ; les tests `module_change_waits_for_graphs` et `stopped_module_node_plans_nothing` (repris d'`ordonnanceur.md` et de `frame-L3` : `t3dd_module` dépend de `t3dd_frame`, pas l'inverse) ; ce que `reglages.md` §14 demande à ce lot : `settings_changed` des modules au nœud S3, seulement pour les ensembles changés, et au `start` avec tous les champs marqués ; copies publiées insérées au `start` d'un module et retirées à son `stop` ; annuaire des modules pour `command.module_absent` ; **DEC-226** : la ligne `t3dd_module` de `tools/crates.tsv` (texte ci-dessous) et la carte régénérée, dans le commit qui crée la crate | `crates/t3dd_module/**` ; dans `tools/crates.tsv`, la seule ligne `t3dd_module` ; `docs/architecture/crates.md` (régénéré) | L1, L4 ; `reglages-L1` ; `ordonnanceur-L4`, `ecs-L6`, `frame-L3`, `commandes-L2`, `reglages-L2` | tests d'ordre (100 lancements), d'échec, de module éteint ; `module_change_waits_for_graphs`, `stopped_module_node_plans_nothing` ; **seconde passe (DEC-142)** : la clé `needs`, l'état `Blocked` et sa relecture quand un fait change, `blocked_module_says_why` ; **troisième passe (DEC-203)** : la clé `reloadable`, `LoadFingerprint` et `check_load_fingerprint`, la liste de ce qu'un module a inscrit, vidée après `stop` ; `module_restart_leaves_nothing`, `declare_replays_identically`, `load_fingerprint_mismatch_refused_readably` |
| L7 façade (**coupé en L7a puis L7b par l'amendement 25, DEC-237** : la table de l'amendement 25 remplace cette ligne) | `t3dd_engine`, graine de session, faits de la machine poussés au registre (dont les quatre dossiers de l'utilisateur, absents quand le système n'en donne pas), ce que `reglages.md` §14 demande à ce lot : lecture des faits du socle et de la topologie, ligne de commande (`--set`, `--settings-file`, `--fact`), les deux ensembles de la façade `EngineCoreSettings` et `CommandCoreSettings` (§9 ; `CommandSettingsValues` à la construction, `Registry::apply_settings` depuis `settings_changed`), lecture des fichiers et gel avant les services du socle, registre passé au conducteur, profil de lancement ; **création de l'ordonnanceur et attache du conducteur** (`ordonnanceur.md` §14), commandes de ce design (dont `profiling.status` et son champ `mode`, §9) ; **l'exemple `examples/p1-simulation`** : il le crée, le branche sur l'allocateur, la liste des modules et la marque, et crée vides les fichiers des autres lots (table ci-dessous) ; la partie « test bloquant » de C-2 ; DEC-136 : `EngineRole` et le réglage `engine.role` (refus au démarrage, création des pistes selon le rôle), les réglages `command.play.*` dans `CommandCoreSettings` (`commandes.md` §9.4), les champs de `engine.info` ; dans le manifeste de l'exemple, une option `multiplayer-test` qui active `paired-tracks` et `rollback` de `t3dd_frame` (pour `frame-L9` et `frame-L10`) ; la création des pistes d'un rôle par commande (`frame.pairing.create` par son nom, §3.12), sans aucun type d'une option ; **seconde passe** : `CommandCoreSettings` prend aussi `job.checkpoint_dir`, `job.checkpoint_kept` et `command.search.synonyms` (`commandes.md` §9.4) ; `engine.info` dit l'allocateur pris par cible et les modules bloqués | `crates/t3dd_engine/**` ; `examples/p1-simulation/Cargo.toml` (toutes les dépendances de l'exemple déclarées d'emblée ; une dépendance qui manque s'ajoute par un correctif de L7, jamais par un autre lot), `src/main.rs`, `README.md`, `src/engine_modules.rs` (généré), `tests/alloc_frame.rs`, `tests/alloc_per_task.rs` ; l'entrée de l'exemple dans la ligne `members` du `Cargo.toml` racine ; les coquilles des autres lots jusqu'à sa fusion | L5, L6, L8 ; `commandes-L3` (le manifeste de l'exemple nomme `t3dd_link`) ; `ordonnanceur-L5` (sonde d'allocation, pour C-2 par tâche) ; `frame-L3` | C-2, les deux tests (`tests/alloc_frame.rs`, `tests/alloc_per_task.rs`), sur `p1-simulation` ; `engine_role_needs_what_it_needs` ; `project.module.check_presence` ; taille de l'annuaire relevée (`directory_bytes_reported`, §3.6 : elle tranche l'estimation de 3,5 Kio) ; **troisième passe** : faits `host.caller_may_wait` (du fournisseur de fils) et `device.class` poussés au registre ; le fait `memory.copy_saturation_threads`, mesuré par une tâche de fond de la boucle (`frame.md` §3.9), publié par la façade, rangé par machine dans `os.user_cache_dir`, absent tant que la mesure n'est pas faite ; le fournisseur du fait dérivé `cpu.throttled` (il lit au point de service la valeur atomique que `t3dd_tasks` tient, `ordonnanceur.md` §3.25 point 3, et n'écrit le fait que quand il change, absent quand la sonde est trop vieille) ; le fait `cpu.level_ratio` (passe de cohérence du 2026-11-19, `reglages.md` §3.6, `ordonnanceur.md` §3.25 point 3 : le rapport entre niveaux de cœurs que `t3dd_tasks` mesure au démarrage là où le système ne donne pas leur capacité ; la façade l'écrit au registre comme `cpu.throttled`, absent quand la mesure ne sépare pas les niveaux ; la sonde est alors bloquée et le dit, `level_ratio_unmeasured`, sans repli chiffré) ; le fait `clock.resolution_ns`, la résolution de l'horloge monotone (le plus petit écart non nul sur une courte série), lu une fois au démarrage, qui ne change pas en marche (la sonde de vitesse d'`ordonnanceur.md` §3.25 s'y bloque là où l'horloge est trop grossière) ; le fournisseur de fils choisi à la création de l'ordonnanceur (`NativeThreads` par défaut) ; **amendement 3** (DEC-228, §3.7 étape 1) : `MonotonicClock::start`, `ThreadStopwatch::calibrate` et `t3dd_journal::set_clock` à la première étape du démarrage ; `clock.resolution_ns` lu sur `MonotonicClock` |
| L8 projet | la crate entière, manifeste compris : logique des commandes `project.*` de l'outil `t3dd` (liste et description des modules pour la fenêtre de l'éditeur, ajout, retrait avec `cascade`, marque `only_in` à trois valeurs et marque par défaut d'un module, options `t3dd-development` et `t3dd-test`, génération et vérification de la liste, marque de construction (avec, DEC-136, l'état des options `rollback`, `paired-tracks`, `replication`), catalogue enrichi, preuve de présence, suggestions dont les modules par défaut absents et un `net` qui ne sert pas) ; **DEC-226** : la ligne `t3dd_project` de `tools/crates.tsv` (texte ci-dessous) et la carte régénérée, dans le commit qui crée la crate | `crates/t3dd_project/**` ; dans `tools/crates.tsv`, la seule ligne `t3dd_project` ; `docs/architecture/crates.md` (régénéré) | L0, L1, L4 (pas l'outil `t3dd` : c'est lui qui se branche sur cette crate, `commandes-L6`) | tests sur un jeu d'essai avec et sans un module, dans les trois sorties (développement, « test », « production ») ; `build_mark_reports_multiplayer_options` ; chaque action de la fenêtre des modules (§9 « Dans l'éditeur ») jouée par sa commande ; **seconde passe** : la ligne de l'allocateur par cible (`allocator_line_follows_target`, DEC-153) ; `project.vcs.generate`, `project.vcs.status`, la préparation git de `project.create`, `VersionProvider` et `GitProgram` (DEC-145, §3.15), tests `project_create_prepares_git`, `vcs_generate_is_idempotent`, `vcs_prepare_off_writes_nothing`, `lfs_missing_is_reported`, `module_manifest_lines_sorted` ; **troisième passe** : la liste générée calcule l'empreinte de chargement de chaque module (`LoadFingerprint`, §3.16 point 5) |
| L9 bancs | les cinq bancs de ce design, par un agent de mesures : `bench/alloc-frame` (C-2 publié, en plus des tests bloquants de L7 ; et le facteur de `memory.pool.default_block_bytes`, blocs de 1, 4 et 16 pages), `bench/journal`, `bench/maths-enveloppe` (enveloppes et méthodes réécrites, §3.11.4), `bench/demarrage` (dont l'étalonnage de `quanta`) ; et un cinquième, `bench/pool` (question 12, DEC-129 : nos deux formes du pool face à `SlotMap` et `DenseSlotMap`, opérations de la partie C de `prep-memoire` ; règle de DEC-130 : aucune opération plus lente que `slotmap` au-delà du bruit, et notre avance au parcours gardée) | `bench/alloc-frame/**`, `bench/journal/**`, `bench/maths-enveloppe/**`, `bench/demarrage/**`, `bench/pool/**` | L7 ; `frame-L7` (régime établi de l'exemple) | chiffres et seuils de §12 publiés, avec la machine, la commande et le commit ; **seconde passe** : B2 (défauts de page, avec et sans pré-chauffage) et les tampons directs dans `bench/alloc-frame`, B4 (centiles) dans `bench/journal`, B6 (témoin de handle de 32 bits) dans `bench/pool`, la durée d'étalonnage de l'horloge par plateforme dans `bench/demarrage` |
| LT outillage | **le seul lot qui écrit `xtask/**` et `tools/check.sh`** (tranché avec `commandes.md`) ; il reçoit des autres designs des **demandes**, qu'il implémente : de ce design, les contrôles de §3.6 dans `dev.crate_graph.check` (dont les marques `only_in` et la dépendance refusée vers `trillion3d-math`), le **contrôle des features propres à une plateforme** (DEC-117 : la marque du manifeste lue, la feature activée seulement sur ses plateformes dans `tools/check.sh` et la CI, toute autre feature construite sur les trois systèmes), `dev.math_api.check`, `dev.math_usage.measure`, la feature `instrumentation-on-demand` de `t3dd_profiling`, et l'étape qui lance `t3dd project.module.check` et `check_presence` sur `p1-simulation` ; de `commandes.md` (`1a9ad54`, §13) : les commandes `dev.*` déclarées avec sa macro, `cargo xtask catalog` et `cargo xtask call`, le portage de `bench/temps-de-build/measure.sh` (DEC-100) en `dev.build_time.run_series`, l'étape `command-parity`, la page `docs/manual/workspace-tools.md` mise à jour ; de `reglages.md` (son L5) : `dev.hardcoded.check` et les étapes `hardcoded` et `settings-coverage` ; les reports inscrits pour le contrôle de conformité dans `docs/plan/ETAT.md` (lots `P1-conformity-script-fixes` et `P1-conformity-quoted-names`) ; de tout autre design, ce qu'il y inscrit de la même façon | `xtask/**`, `tools/check.sh`, tout `tools/check-conformite.sh`, section « Licences » comprise (retirée sans portage : question A2 de `workspace.md`, tranchée en (a), DEC-224), `tools/conformity/**`, `tools/gen-carte-crates.sh`, `tools/gen-index-specs.sh`, `tools/gen-squelette.sh`, `tools/normaliser-etudes.sh` (retirés par LT), `crates/t3dd_profiling/**`, `bench/temps-de-build/**`, `docs/manual/workspace-tools.md`, `.github/workflows/ci.yml`, `bench/shared/**`, la ligne `members` du `Cargo.toml` racine (raccordée à la fusion par l'agent qui conduit le chantier, DEC-082), et, dans les projets de `bench/` qui recopient les listes de variables, les copies, `LEFT_OUT_OF_XTASK`, les tests de listes (`the_lists_shared_with_xtask_are_the_same`, `the_variable_lists_follow_xtask` et leurs pareils, dans `bench/*/src/main.rs`) et leur `Cargo.lock`, retirés ou raccordés par LT (`workspace.md` §15.5, demande D5) | amendement validé de `docs/design/workspace.md` ; L0 ; pour chaque demande, le lot qui fournit ce qu'elle appelle (L7 et L8 pour l'étape `project.module.*`, L1 et L2 de `commandes.md` pour les commandes `dev.*`) ; passe par passe, les attentes de `workspace.md` §14 (ci-dessous) | contrôles de §12 ; chaque étape demandée présente dans `tools/check.sh --help` et dans la CI ; ceux de chaque passe (`workspace.md` §14) |

**Les fichiers de l'exemple que L7 crée vides** (une fonction d'entrée vide et un commentaire
de module, appelés par `main.rs` avec une signature que fixe la façade) ; chacun appartient,
dès la fusion de L7, au lot nommé, et L7 n'y touche plus :

| Fichier | Lot propriétaire |
|---------|------------------|
| `examples/p1-simulation/src/world_demo/mod.rs` | `ecs-L8` |
| `examples/p1-simulation/src/scene_demo/mod.rs` | `scene-L7` |
| `examples/p1-simulation/scenes/` (dossier, porté par un fichier vide `scenes/.gitkeep`) | `scene-L7` |
| `examples/p1-simulation/src/output_stage.rs` | `frame-L7` |
| `examples/p1-simulation/settings/project.toml` | `reglages-L6` |
| `examples/p1-simulation/tests/commands_end_to_end.rs` | `commandes-L8` |
| `examples/p1-simulation/tests/shipped_outputs.rs` | `commandes-L8` |
| `examples/p1-simulation/scripts/commandes-demo.jsonl` | `commandes-L8` |

D'autres lots créent eux-mêmes des fichiers neufs dans l'exemple, que L7 ne touche pas :
`frame-L7` (`scripts/frame-replay.jsonl`, `tests/replay.rs`, `tests/frame_transitions.rs`) ;
`reglages-L6` (`tests/settings_integration.rs`, et, s'il en a, les fichiers
`settings/platforms/*.toml` et le script de démonstration des réglages ; tout `settings/**`
de l'exemple est à `reglages-L6`). `ecs-L8`, `frame-L7`,
`scene-L7`, `reglages-L6` et `commandes-L8` attendent la fusion de L7.

L0b ne bloque pas L1 : L1 à L4 et L8 ne prennent que des clés de L0 ; tout lot qui emploie
une clé de L0b l'attend (les lots des cinq autres designs, `commandes-L2` pour `syn`, `quote`,
`proc-macro2`, et LT4 pour `toml_parser` et `syn`). L1 et L2 partent en parallèle ; L3 attend L1 ; L4 attend L3 ; L5 attend L4 ; L8 attend L4.
L6 et L7 attendent les autres designs de P1. **LT se livre en sept passes, LT1 à LT7, jamais en
parallèle avec lui-même** (détail, fichiers et critères : `docs/design/workspace.md` §14, qui nomme les sept passes depuis la seconde passe d'amendement ; LT7, née de DEC-136, y est reprise),
chacune partie de `develop` après la fusion de la précédente, sur sa propre branche, relue,
contrôlée et fusionnée avant que la suivante parte :

| Passe | Contenu | Attend |
|-------|---------|--------|
| LT1 graphe et features | contrôles de §3.6 (dont, DEC-136, le refus d'un module sans l'hôte `server` dans un programme serveur, test `server_graph_refuses_client_module`), features propres à une plateforme (DEC-117), `instrumentation-on-demand` ; seconde passe (`workspace.md` §15.17) : place du puits de profilage de la plateforme (T-CPU-15) et compteurs à domaine, compilation du socle pour une cible iOS et une cible Android dans la CI (DEC-142, DEC-153) | ce design et `workspace.md` validés ; L0 |
| LT2 série et bancs | `bench-runner` (`bench/shared`) membre du workspace, listes de variables uniques, `dev.build_time.run_series` (fin de `measure.sh`), étape `bench` en Rust ; la ligne `members` et les tests de listes des bancs ; seconde passe (T-BUILD-4, `workspace.md` §15.10) : la mesure d'unification des options par `cargo build --timings`, `wild` documenté sous Linux | LT1 ; `serde_json` déclaré par L0 (section « Commands ») |
| LT3 commandes `dev.*` | macro de `commandes.md`, `catalog`, `call`, `dev.math_api.check`, `dev.math_usage.measure`, étapes `command-parity` et `math-api` | LT2 ; `commandes-L1`, `commandes-L2` |
| LT4 conformité en Rust | `dev.conformity.check` (paquet `tools/conformity`, et son entrée dans la ligne `members` du `Cargo.toml` racine), ses reports (`ETAT.md`), corpus de cas | LT3 ; `toml_parser` et `syn` déclarés (L0b) ; réponses A1, A2, A6 de `workspace.md`, données par DEC-224 (toutes (a)) |
| LT5 réglages | `dev.hardcoded.check`, étapes `hardcoded` et `settings-coverage` | LT4 ; L1 à L4 de `reglages.md` |
| LT6 modules | étape `module-presence` (`project.module.check`, `check_presence` sur `p1-simulation` ; DEC-136 : la marque de l'exemple construit sans options dit `rollback`, `paired-tracks`, `replication` absentes) | LT5 ; L7 et L8 de ce design ; `commandes-L6` (`t3dd_cli`) |
| LT7 options du multijoueur (DEC-136) | une étape `multiplayer-options` de `tools/check.sh` et de la CI : `t3dd_command`, `t3dd_ecs` et `t3dd_frame` construits et testés sans option, puis avec chacune de leurs options (`rollback`, `paired-tracks`, `replication`), puis avec toutes ; `p1-simulation` avec et sans `multiplayer-test` ; **seconde passe** (demandes de `scene.md` et `reglages.md`) : l'étape `toml-1-0` (chaque fichier TOML écrit par le moteur dans le dépôt et dans l'exemple relu par un lecteur indépendant de TOML 1.0, le `tomllib` de Python, version épinglée entre 3.11 et 3.14, outil de contrôle seulement, jamais dans un binaire) et l'étape `scene-canonical` (relire puis réécrire chaque scène du dépôt donne le même fichier, `t3dd scene`) ; et (demande d'`ecs.md`, B5 `prep-ecs-xarch`) l'étape `xarch-identity` : le test d'identité d'une architecture à l'autre, écrit à `ecs-L5` et complété à `ecs-L10`, joué sur arm64, x86-64 et `wasm32-wasip1` sous `wasmtime`, outil de CI jamais lié (`workspace.md` §15.17) | LT6 ; `commandes-L1`, `ecs-L10`, `frame-L9` (les lots qui écrivent le code des options) ; `scene-L7`, `reglages-L6`, `commandes-L6` (les fichiers et l'outil que les deux étapes lisent) |

**`bench/shared/**` et les copies des listes dans les bancs** (règle de `workspace.md`
§15.5) : jusqu'à LT2, seuls les lots des bancs préparatoires de P1 y écrivent ; LT2 attend la
fusion des bancs préparatoires **qui étaient en cours à la validation**, `prep-pistes` et
`prep-commandes-recherche`, fusionnés le 2026-11-19 (`002c127`, `cd6f691`) : attente tenue
(DEC-223 ; décision de l'agent qui conduit, qui remplace « tous les bancs préparatoires de
P1 ») ; ensuite, LT seul, et un banc préparatoire écrit après LT2 lui demande ce qu'il faut y
changer. **La section « Licences »
de `tools/check-conformite.sh`** suit la question A2 de `workspace.md`, tranchée en (a)
(DEC-224) : LT4 retire tout le script, et la section disparaît sans être portée dans
`tools/conformity` (l'étape `deny` de `tools/check.sh` la couvre).

**Aucun fichier n'appartient à deux lots, sauf la table des crates et sa carte.** L0 ne crée
aucun fichier sous `crates/` : chaque crate nouvelle naît entière, manifeste et `src/lib.rs`
compris, dans le lot qui la possède (L4, L5, L6, L8). Une ligne de `tools/crates.tsv` sans
crate derrière n'est **pas** admise : `cargo xtask crate-graph`, une étape par défaut de
`tools/check.sh`, la refuse (violation `MissingFromWorkspace`, `xtask/src/crate_graph.rs`), et
une crate sans ligne est refusée de même (`MissingFromTable`). Aussi, depuis DEC-226, chaque lot
qui crée une crate inscrit sa ligne dans `tools/crates.tsv` et régénère
`docs/architecture/crates.md` par `tools/gen-carte-crates.sh` (par `dev.crate_map.generate`
une fois le script retiré par LT4, `workspace.md` §15.7), **dans le même commit** que la
crate. Ces deux fichiers ont ainsi plusieurs écrivains, une ligne chacun : L0 (la description
de `t3dd_base`), L4, L5, L6, L8, `commandes-L3` (`t3dd_link`) et `reglages-L2`
(`t3dd_settings_macros`) ; quand deux de ces lots se fusionnent l'un après l'autre, l'agent
qui conduit le chantier garde les deux lignes et régénère la carte à la fusion, comme pour
`Cargo.lock` (DEC-082). Les lignes des quatre crates de ce design, colonnes séparées par des
tabulations (nom, chantier, couche, design, type, description) :

```
t3dd_collections	P1	0	docs/design/core.md	lib	Engine containers: hash maps, interned names, queues and rings, small containers and content hashes.
t3dd_journal	P1	0	docs/design/core.md	lib	Engine log, written without allocation or contention.
t3dd_module	P1	1	docs/design/core.md	lib	Module contract: descriptors, directory and lifecycle of the engine's modules.
t3dd_project	P1	5	docs/design/core.md	lib	Tooling for a game project: module list, catalogue and presence proofs; never linked into a host.
```

Parmi les lots de ce design, quatre touchent le
`Cargo.toml` racine, chacun sa partie et jamais deux à la fois : L0 les sections
« Foundation » et « Commands », L0b les sections des cinq autres designs (seul auteur de
`[workspace.dependencies]` pour P1 avec L0 : aucun autre lot, ni l'agent qui conduit, n'y
écrit) ; L7, LT2 et LT4 la ligne `members`, chacun **son entrée** (l'exemple,
`bench/shared`, `tools/conformity`),
raccordée à la fusion par l'agent qui conduit le chantier (DEC-082) ; le motif `crates/*`
des membres prend chaque crate à sa naissance ; `Cargo.lock` est raccordé par l'agent qui conduit le chantier à chaque fusion
(DEC-082). Les autres designs n'écrivent ni `xtask/**` ni `tools/check.sh` : ils y inscrivent
des demandes au lot LT.

## 15. Amendements

Amendement 1 (2026-11-19, DEC-226, validé avec la décision) : chaque lot qui crée une crate inscrit sa ligne dans `tools/crates.tsv` et régénère la carte (§14 : L0, L4, L5, L6, L8). Le design a été validé le 2026-11-19 (DEC-225).

**Amendement 2 (2026-11-19, validé par DEC-227)** : ce que les lots `core-L1`,
`core-L2` et `core-L0b` ont trouvé d'impossible ou d'absent dans le design. Le statut et le bloc
« Validation » ne changent pas ; jusqu'à la validation de l'amendement, les lots touchés
attendent sur ces points.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | `EngineError.field` nommait `FieldPath`, défini dans `t3dd_reflect`, au-dessus de `t3dd_base` | `FieldPath` descend dans `t3dd_base` : 32 octets, rangs écrits en entiers de longueur variable, au moins 6 pas de toute taille et jusqu'à 31 petits ; `FIELD_PATH_BYTES` = 31, constante nommée (invariant de structure, règle n°4) ; le sens des rangs reste à la réflexion, qui le réexporte (`ecs.md`, amendement 1) | §3.3, §4 |
| 2 | `details: Option<ErrorDetails>` : type défini nulle part ; `commandes.md` parlait d'un `DetailsRef`, défini nulle part non plus | plus de champ : les détails sont **les valeurs nommées du message** (clés = noms du gabarit) ; pour un message construit hors de la frame, sa liste de détails ; `hint` et `hint_command` passent dans le gabarit statique. `EngineError` = `{ code, message, field, retryable }`, 120 octets au plus, sous le seuil de 128 du lint `clippy::result_large_err` que le workspace refuse (`commandes.md`, amendement 2) | §3.3, §4 |
| 3 | `EncodedArgs` logeait des textes statiques dans des valeurs de 8 octets (un `&'static str` en fait 16), et l'historique du journal, en mots, aurait dû reconstruire des références, ce qui demande `unsafe` ; même chose pour le site dans l'en-tête | aucune référence dans des mots : un texte, statique ou non, est **copié** ; le site du journal prend un **rang** que lui donne le service, seul écrivain de l'historique, au premier rangement ; l'enregistrement de l'écrivain (dans son anneau, des valeurs Rust) garde la référence ; l'historique des modules porte le rang du module | §3.3, §3.4, §3.5, §3.6, §4 |
| 4 | le tampon de 104 octets n'avait pas de place pour l'étiquette de type de ses 13 valeurs | 12 places et un mot de 12 étiquettes de 4 bits (104 octets, 128 avec l'en-tête : inchangé) ; un texte de 95 octets au plus ; une erreur a 6 places (`MessageArgs`) | §3.3, §3.5 |
| 5 | `TransferCurve` (`t3dd_base`, écrit par `core-L1`) et `color::ColorCurve` (`t3dd_math`, écrit par `core-L2`) : deux noms, mêmes valeurs | `t3dd_base` possède le nom (`TransferCurve`, l'étiquette que porte `ColorSpace`) ; `t3dd_math` le réexporte et en donne les calculs (`TransferMath`) ; `t3dd_math` dépend désormais de `t3dd_base` (pas de boucle) | §3.1, §3.11.1, §3.13, §4, §14 (L2) |
| 6 | `sysctl` était réservée à macOS, `page_size` et `sysinfo` à Linux et Windows, alors que §3.14 lit la page et la mémoire sous iOS, iPadOS et Android (DEC-148) | `sysctl` sous `any(macos, ios, tvos, visionos)`, les systèmes d'Apple que la crate porte (pas watchOS, d'où le refus de `target_vendor = "apple"`) ; `page_size` et `sysinfo` sous `any(linux, android, windows)` ; §6.3 dit les colonnes « systèmes d'Apple » et « Linux, Android », et deux lectures à vérifier sur un appareil | §3.8, §6.3, §10 |
| 7 | les fonctions transcendantes sous `deterministic` renvoyaient à « la voie `libm` », que §10 refusait ; `core-L2` a écrit les siennes (1 à 3 ulp) | la crate `libm` 0.2.16 (MIT, sans dépendance, sans ses options), optionnelle, prise par l'option `deterministic` (pour glam par son option `libm`, et en direct) ; précision publiée par fonction, seuil 1 ulp en `f32` ; les fonctions écrites à la main sont retirées ; la clé s'écrit dans « Foundation » par `core-L0b` | §3.11.1, §3.11.2, §3.12, §10, §11, §12, §14 |
| 8 | le sens de la projection n'était pas écrit | repère droitier, y vers le haut, regard vers −z ; profondeur inversée sur [0, 1], 1 au plan proche, 0 à l'infini ; le sens vertical propre à chaque API graphique est à P2 | §3.11.2, §4, §12 |
| 9 | `joltc-sys` et `kira` sont dans `[workspace.dependencies]` sans design qui les cite ; le contrôle de LT1 les refusera | retirées par `core-L0b` (DEC-175 : les ponts Rust de Jolt ne sont pas repris ; DEC-185 : `kira` écartée) ; détail dans `workspace.md`, amendement 2 | §14 (L0b) |

Tests ajoutés (§12) : `engine_error_fits_under_the_large_error_threshold`,
`encoded_args_roundtrip_every_kind`, `text_arg_cut_at_char_boundary`, le refus à la compilation
d'un gabarit mal nommé, `field_path_capacity_and_text` (L1) ; `projection_convention_holds`,
`deterministic_transcendentals_error_published` (L2) ; `journal_history_resolves_site_by_rank` (L5).
Alternatives pesées : §11, six lignes marquées « amendement 2 ». Aucun `unsafe`, aucune
crate-frontière. Ce qui reste à vérifier : la lecture de la pression dans le bac à sable d'iOS et
d'Android (§6.3), et la taille de `ErrorMessage` (64 octets attendus, le test le dit sur chaque
cible).

**Amendement 3 (2026-11-20, validé avec DEC-228)** : ce que la compilation de `core-L1` a
trouvé. Le test `monotonic_clock_never_goes_back_across_threads` échouait : `quanta` lit le
compteur du processeur sans barrière (sur aarch64 comme sur x86-64), et une lecture prise sur un
fil pouvait sortir plus petite qu'une lecture publiée avant elle par un autre fil. Le statut et
le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | `MonotonicClock` lisait `quanta` : 8 fils × 100 000 lectures en `release`, 61 760 et 64 825 reculs face à une lecture publiée par un autre fil, sur deux essais, jusqu'à 959 ns ; aucun sur un même fil ; aucun avec `std::time::Instant` (environ 17 ns par lecture contre 1,3 ns) | **`MonotonicClock` lit `std::time::Instant`** : l'horloge de tout instant comparé ou trié entre fils (journal, événements, images, `WallClock::sample`) ; `start` ne fait plus d'étalonnage ; dans le navigateur seulement, `quanta` sur l'horloge de la page (origine propre à chaque fil du navigateur, corrigée par la variante à fils de P8b) | §3.3, §3.13, §3.14, §3.16 point 8, §4 |
| 2 | la lecture rapide n'avait plus de place sûre | **`ThreadStopwatch`, le chronomètre d'un fil**, lit `quanta` : `start`, `elapsed`, `lap`, et `calibrate` pour l'étalonnage au démarrage ; il ne rend que des `NanoDuration`, jamais un instant ; ni `Send` ni `Sync` (`PhantomData<Rc<()>>`, Rust sûr), donc deux de ses lectures prises sur deux fils ne se rencontrent jamais ; pour le profilage, les chronos internes, une attente bornée en temps | §3.3, §3.7, §4, §10 |
| 3 | Q-D1 lisait « monotone » sur un seul fil | **Q-D1 revue** : « monotone » se lit entre fils ; chaque source gagne sur un point, on combine (DEC-130) ; la première mesure (0 recul sur 10⁸ appels) ne comparait que des lectures d'un même fil | §3.3, §8, §11, §12 (Q-D1, « Résultats de `prep-memoire` ») |
| 4 | le journal datait chaque enregistrement retenu par une lecture rapide, puis fusionnait les anneaux des fils par instant : **une lecture rapide dans un chemin chaud dont le résultat se compare entre fils** | le journal prend ses instants de `MonotonicClock`, donnée par la façade (`set_clock`) : environ **17 ns par écriture retenue au lieu de 1,3 ns**, rien pour un enregistrement écarté ; l'ordre de l'historique devient juste | §3.5, §3.7, §4, §14 (L5, L7) |
| 5 | l'étalonnage de `quanta` tombait dans `MonotonicClock::start` | la façade le déclenche par `ThreadStopwatch::calibrate` à la même étape ; `bench/demarrage` en publie toujours la durée | §3.7, §12, §13 |

Ce que les autres designs gardent : ils nomment `MonotonicClock`, juste partout ; seul son coût
change. Deux usages d'`ordonnanceur.md` (rotation avant sommeil, boucle témoin) mesurent une
durée sur un seul fil et pourraient prendre `ThreadStopwatch` par leur propre amendement ; rien ne
les y oblige (§13). Tests ajoutés (§12) : `monotonic_clock_never_goes_back_across_threads`, qui
reste et joue sur la CI des trois systèmes ; `thread_stopwatch_never_goes_back_on_one_thread` et
deux tests de compilation qui refusent de passer ou de partager un `ThreadStopwatch` (L1) ;
`journal_merge_keeps_cross_thread_order` et `journal_clock_set_once` (L5). Alternatives pesées :
§11, quatre lignes nouvelles marquées « amendement 3 » et celle de l'horloge de la bibliothèque
standard, reprise ; une ligne nouvelle de §8 (la lecture ordonnée du compteur,
refusée parce qu'elle demande `unsafe`). Aucun `unsafe`, aucune crate-frontière, aucune
dépendance nouvelle ; `quanta` reste la seule dépendance tierce de `t3dd_base`, version et options
inchangées. Ce qui reste à vérifier : le coût de `MonotonicClock` hors de la machine de mesure
(publié par `bench/journal` et `bench/demarrage` là où ils tournent) et l'absence de recul de
`std::time::Instant` entre fils sur Linux et Windows (le test le joue sur la CI).

**Amendement 4 (2026-11-20, validé par DEC-229)** : ce que la relecture complète de `core-L1` a
corrigé et qui touche l'interface. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | un `StableId` passé en valeur de message s'écrivait sans son tiret, et sa forme écrite ne se relisait pas ; un `f32` s'affichait comme un `f64` (`0.1_f32` donnait `0.10000000149011612`) | deux sortes de plus, `StableId` (13) et `Float32` (14), et leurs écrivains `stable_id` et `float32` ; `Wide` s'écrit sous la forme d'un `AssetId` ; 15 sortes sur 16 possibles avec 4 bits | §3.3, §4 |
| 2 | le contrat d'`EncodeArg` n'était pas écrit : un encodage qui écrivait zéro ou deux valeurs décalait toutes les suivantes sous le mauvais nom | une valeur par appel, écrit dans le trait ; `ArgWriter::write_all`, seul écrivain des valeurs d'un message (la macro `message!` s'en sert), retire une valeur mal encodée ; après une valeur retirée, plus rien ne s'écrit ; un texte laisse une place à chaque valeur qui le suit ; un gabarit qui nomme deux fois la même valeur, ou plus de 6 valeurs, est refusé à la compilation | §3.3, §4 |
| 3 | la graine de session n'avait pas de forme texte, alors que `id.session_seed` se donne en texte et que l'état d'une source se sauve ; une graine au bit de poids fort à 1 (réservé aux identités non tirées) passait | `SessionSeed::write_text` et `parse`, 16 chiffres hexadécimaux (`SESSION_SEED_TEXT_BYTES`) ; `IdSource::new` rend `Result` et refuse cette graine (`base.session_seed_not_drawn`) | §3.3, §4 |
| 4 | le tampon d'un code temporel avait 16 octets, un de moins que son plus long texte (`255:255:255;65535`) | `TIMECODE_TEXT_BYTES` = 17 ; une cadence de code temporel au-delà de 65 535 est refusée par un message qui dit la limite | §3.13, §4 |
| 5 | les listes de valeurs d'un mot-clé (refus « attendu : … ») étaient tenues à la main | `ALL` pour `ExtensionTrust`, `TimeScale` et `WallSource`, tenues par un test qui passe par un `match` sans joker | §4, §12 |

Tests ajoutés (§12, L1) : `dropped_value_never_shifts_the_next_under_its_name`,
`text_leaves_a_slot_to_each_value_after_it`, `built_message_fills_its_hint_from_its_details`,
`encoding_of_more_or_less_than_one_value_is_dropped`, deux tests de compilation (plus de 6 noms,
un nom en double), `timecode_text_holds_its_largest_fields`,
`timecode_rate_past_16_bits_names_the_limit`, `rational_time_fast_paths_match_wide`,
`session_seed_text_roundtrip`. Aucun `unsafe`, aucune dépendance nouvelle ; tailles inchangées
(`EngineError` 120 octets, `ErrorMessage` 64).

**Amendement 5 (2026-11-20, validé par DEC-230)** : le second tour de la relecture de `core-L1`.
Un texte laissait une place à chaque valeur qui le suit, mais un identifiant de 128 bits
(`StableId`, `AssetId`) en prend deux : `message!("cannot load {path} for {id}", …)` avec un long
chemin perdait l'identifiant. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | `write_all` ne savait pas combien de places prend chaque valeur à venir | `EncodeArg::slots`, 1 par défaut, 2 pour une valeur écrite par `wide` ou `stable_id` (`StableId`, `AssetId`, et à travers une référence) ; `write_all` en fait la somme une fois, sans allocation ; une crate qui écrit une valeur de 128 bits redéfinit `slots` ; `checked` borne le nombre de noms, pas les places : une valeur qui ne tient plus est retirée et signalée, jamais décalée | §3.3, §4 |

Test ajouté (§12, L1) : `text_leaves_two_slots_to_an_identifier_after_it`. Aucune implémentation
existante ne casse (défaut à 1).

**Amendement 6 (2026-11-20, validé par DEC-233)** : le premier tour de la relecture complète de
`core-L2`. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | la boîte transformée (M5) arrondissait son centre et sa demi-étendue chacun de son côté : la boîte rendue pouvait ne plus contenir la boîte de départ, même par l'identité (bas = 1 + 2⁻²³, haut = 1 + 2·2⁻²³ donne un bas plus haut), et le culling écarter un objet qui touche le bord | la boîte se calcule à partir des coins : pour chaque terme, le plus petit (ou le plus grand) des deux produits, ajoutés dans l'ordre de la transformation d'un point ; l'arrondi garde l'ordre, donc la boîte rendue contient chaque coin calculé ; une seule écriture, le noyau commun, pour la boîte seule (`Aabb::transformed`) comme pour la série, qui restent égales au bit près ; la boîte seule ne passe plus par glam : elle prend les séries de `wide` une ligne par voie, mêmes bits que la série, et sa vitesse se remesure à `bench/maths-enveloppe` (L9) ; une boîte vide (une borne basse au-dessus de la haute) reste vide ; bornes finies | §3.11.1, §3.11.2, §12 |
| 2 | `child_key(parent, index)` était la somme de la clé et du rang : les clés se recouvrent (`child_key(child_key(P, 1), 0) = child_key(P, 1)`), et un enfant tirerait les mêmes nombres que le premier de ses enfants | la clé d'un enfant mélange la clé du parent et le rang par un bloc de Philox, sur un **flux réservé aux clés enfants** (le dernier flux, `u64::MAX`), pour qu'elle ne soit jamais aussi un tirage du parent sur le flux 0 (relecture, tour 2), toujours sans état et identique sur toutes les architectures ; un test vérifie l'absence de recouvrement sur plusieurs générations | §3.16 point 2, §4, §12 |
| 3 | sous `deterministic`, les séries `f64` passaient à deux voies (`f64x2`), même celles qui ne font que des calculs voie par voie (`normalize_f64`, `relative_to_camera`) : plus lentes, sans rien gagner en exactitude | la largeur figée vaut pour ce dont le résultat dépend de la largeur (les réductions, comme les sommes) ; une série purement voie par voie garde sa largeur la plus rapide sous l'option, puisque ses bits ne changent pas ; la fixture `deterministic` le vérifie | §3.11.2, §3.12 (T-CPU-13), §12 |

Aucun `unsafe`, aucune dépendance nouvelle.

**Amendement 7 (2026-11-20, validé par DEC-233)** : la conformité de `core-L2`. Le statut et le
bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | les séries (`lanes::transform_points(m, points, out)` et les autres) n'avaient pas de retour : des longueurs d'entrée et de sortie différentes auraient planté | chaque série rend `Result<(), SeriesLengthError>` : une erreur rendue, jamais un plantage (règle 07) | §4 |
| 2 | le §4 ne nommait pas des ajouts publics que le design demande ailleurs | entrent au §4 : `Aabb::is_empty` et `draw::CHILD_KEY_STREAM` (amendement 6), `lanes::sum_f32` et `sum_f64` (ordre fixe des réductions, §3.12), le module `transcendental` (le seul chemin des fonctions transcendantes, §3.12), `Vec4` et `Mat4` (la projection), les séries de M1 à M9 | §4 |
| 3 | le test qui compare le code machine des enveloppes à celui de glam (§3.11.4, §12 « enveloppes des maths sans coût ») n'était donné à aucun lot | il revient à `core-L9`, avec `bench/maths-enveloppe` : il compile les deux en release et compare, fonction témoin par fonction témoin | §12, §14 (L9) |
| 4 | sous `deterministic`, le signe d'un zéro pouvait différer entre ARM et x86 (`min`/`max`, somme des voies de `dot`) | sous l'option, un zéro rendu par ces opérations est ramené à +0 ; la fixture couvre une boîte qui passe par 0 sous une transformation à coefficient nul | §3.12, §12 |

**Amendement 8 (2026-11-20, validé par DEC-233)** : ce que le lot `core-L3` et son premier tour de
relecture ont trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | `PoolFull` perdait la valeur refusée | `PoolFull<T>` la rend à l'appelant | §4 |
| 2 | les types que la façade passe à la crate et qui répondent aux commandes n'étaient pas au §4 | entrent au §4 : `MemorySettingsValues`, `MemoryRuleFacts`, `ArenaPolicy`, `DirectBufferPolicy`, `apply_memory_settings`, `PressureWatcher`, `request_trim`, `AllocatorRelease`, `PoolSizing`, `PoolStats`, `ArenaStats`, `AccountStats`, `AllocatorChoice`, `InstalledAllocator`, `allocator_info`, `memory_status`, les constructeurs `with_policy`, `DEFAULT_POOL_LAYOUT` et `MemorySettingsValues::nudge_after` | §4 |
| 3 | §9 bornait les pools par `memory.allowed_bytes`, §3.16 et §12 par le budget | le budget (`memory.budget_bytes`) ; sur un ordinateur, les deux sont égaux | §9 |
| 4 | §6.2 disait le bloc d'un pool « multiple de la page » à un endroit, « arrondi à la page » à un autre ; tenir le multiple exact donnait des blocs de 16 Mio pour un emplacement de 4 100 octets | le bloc prend le nombre d'emplacements qui remplit `block_bytes`, et son allocation s'arrondit à la page | §6.2 |
| 5 | la lecture de la ligne de cache par `raw-cpuid` sur x86 32 bits n'existe qu'avec SSE ; la mémoire physique illisible n'avait pas de valeur de repli | `raw-cpuid` sur x86-64 seulement, sinon la valeur par défaut de la ligne ; mémoire physique illisible : 2 Gio (`FALLBACK_TOTAL_BYTES`), origine `Fallback` et sa raison | §6.3 |
| 6 | hors macOS, les systèmes d'Apple étaient dits « lus » pour la mémoire permise, qu'ils ne donnent pas | origine `Fallback` avec sa raison, comme Windows | §6.3 |
| 7 | sous Linux sans PSI, la règle de secours comparait la mémoire libre de l'hôte aux seuils du conteneur | la mémoire de travail libre du groupe de contrôle quand une limite existe : la limite moins l'usage, cache de fichiers inactif retiré (`inactive_file`), comme la mesurent les outils de conteneurs | §6.3, §6.4 |
| 8 | sous Windows, `memory.huge_pages = on` donnait le refus `memory.huge_pages_unavailable`, alors que mimalloc y sert les grandes pages | une issue sans erreur, « servies par l'allocateur », seulement pour la mémoire de mimalloc, s'il est installé et que ses grandes pages sont demandées ; un tampon direct, projeté hors de mimalloc, rend le refus avec sa raison, comme sous macOS, iOS et Android | §6.7 |
| 9 | une seule version de mimalloc entre dans un processus | si l'option `mimalloc-v2` est allumée quelque part, `auto` et `mimalloc` donnent la version 2, et `memory.info` le dit | §6.7 |
| 10 | `memory.prefault = off` ne peut rien éviter pour les pools : Rust sûr écrit chaque emplacement à la création d'un bloc | dit tel quel ; le réglage vaut pour les arènes et les tampons directs, `Vec` compris | §6.1, §9 |
| 11 | avec `memory.release.on = trim`, seul un vidage de portée `allocator` donnait le coup de pouce | tout vidage, de pression compris, par `nudge_after` | §9 |
| 12 | l'emplacement d'un pool gardait sa génération hors de l'énumération : 8 octets de trop pour tout type aligné sur 8 | la génération vit dans chaque variante de l'emplacement | §6.2 |

**Amendement 9 (2026-11-20, validé par DEC-233)** : la conformité de `core-L3`. Le statut et le
bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | des éléments publics de `t3dd_alloc`, utiles à la façade, n'étaient pas au §4 | entrent au §4 : `DeviceClass` ; `declare_account`, `accounts`, `tagged_bytes`, `account_events`, `AccountsFull` ; `PressurePoll`, `PressureReading`, `PressureSource`, `PressureThresholds`, `pressure_parts` ; les choix des réglages (`ArenaRetention`, `TrimOnPressure`, `ReleaseOn`, `Prefault`, `HugePages`, `DirectMinBytes`), les constantes `DEFAULT_*`, `arena_policy_in_force`, `direct_buffer_policy_in_force` ; le module `rules` (une règle par réglage dérivé) ; `HugePageAdvice`, `DirectBufferError`, `TrimReport`, `NudgeReport`, `ReleaseUnavailable`, `check_allocator_release`, `memory_returns_to_system` ; `CacheLineLarger`, `FALLBACK_PAGE_BYTES`, `CACHE_ALIGNMENT_BYTES`, `AllocatorInfo` ; `PoolLimits::for_type<T>` (générique, dans la crate du pool qu'il dimensionne) ; `WorkerArena::set_policy` et `stats`, `TaskScratch::vec_with_capacity`, `Pool::len`, `capacity_slots`, `stats`, `slot_bytes`, `DirectBuffer::release`, `is_direct`, `huge_page_advice` | §4 |
| 2 | `TaskScratch::alloc` acceptait un type à destructeur, qui ne tournerait jamais | refusé à la compilation (`needs_drop`), comme `ScratchVec::into_slice` | §4, §6.1 |
| 3 | `MemoryStatus` devait porter le rapport de l'allocateur, les étiquettes, les arènes et les pools | `memory.status` se compose dans la façade (L7) à partir de `memory_status`, `allocator_info`, `accounts()`, `ArenaStats` et `PoolStats` ; `t3dd_alloc`, sous `t3dd_journal`, ne compose pas la réponse | §4, §9, §14 (L7) |
| 4 | la croissance d'un pool devait laisser « un avertissement au journal », que `t3dd_alloc` ne peut pas écrire | le propriétaire du pool relit `stats().growths` à son point de service et journalise la croissance avec le nom du pool ; `PoolFull` et `LayoutNeedsRefuse` se nomment par le propriétaire qui les reçoit | §6.2 |

**Amendement 10 (2026-11-20, validé par DEC-233)** : ce que le lot `core-L4` et son premier tour
de relecture ont trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | `reader(&self) -> RingReader<'_, R>` empêchait d'écrire tant qu'un lecteur vivait : Rust refuse `push(&mut self)` pendant cet emprunt | `RingReader<R>` sans durée de vie : il partage la mémoire de l'anneau par un `Arc` créé une fois, se clone et part sur tout fil ; aucun coût de plus par lecture ; c'est de l'infrastructure, pas une donnée de jeu | §3.4, §4 |
| 2 | « le lecteur recommence » quand un enregistrement change pendant sa lecture | il passe au suivant : avec un seul écrivain, un enregistrement écrasé ne revient jamais, et recommencer rendrait le même refus | §3.4 |
| 3 | la file un-à-un n'avait qu'un type | `SpscRing::new(capacité)` rend le bout qui pousse et `SpscConsumer`, le bout qui reçoit, pour les envoyer sur deux fils sans `unsafe` (la forme que `frame.md` emploie) | §4 |
| 4 | `t3dd_collections` ne dépendait pas de `t3dd_alloc`, et ses données partagées n'étaient pas alignées | la dépendance du §3.1 (`base ← alloc ← collections`) ; les fragments de la table des noms et le mot `newest` de l'anneau prennent `CacheAligned`, seuls sur leur ligne | §3.1, §3.4 |
| 5 | `install_hash_seed` ne disait pas si elle avait pris | le premier appel gagne ; `hash_seed_installed()` le dit ; la façade le vérifie après l'étape 1 et signale une table de noms créée avant (L7) | §3.4, §3.7, §4 |
| 6 | des éléments publics utiles aux commandes `name.*` et au journal n'étaient pas au §4 | entrent au §4 : `NameId::raw`, `from_raw`, `text` ; `InternedNames`, `NameError`, `NameStatus`, `name_status`, `NameSettingsValues`, `apply_name_settings`, `DEFAULT_NAME_MAX_BYTES`, `rules::intern_shards_rule`, `INTERN_SHARDS_MAX` ; les codes `name.too_long`, `name.table_full` ; `SeededHasher`, `FastSet`, `SeededSet` ; `RingRead`, `ReadAfter`, `MAX_RECORD_WORDS` ; `ContentHash::of`, `write_text`, `parse`, `CONTENT_HASH_BYTES`, `CONTENT_HASH_TEXT_BYTES` ; `Ones` | §4 |
| 7 | l'écart entre emplacements de l'anneau (un mot de plus que l'enregistrement) et la mise à zéro d'un tampon de 32 mots à chaque écriture et lecture n'étaient pas chiffrés | `bench/journal` (L9) les mesure ; un emplacement aligné sur la ligne de cache doublerait la mémoire du journal, il ne s'adopte que si la mesure le justifie | §12, §13 |

**Amendement 11 (2026-11-20, validé par DEC-233)** : ce que le second tour de relecture de
`core-L4` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | les bornes de `name.max_bytes` et `name.intern_shards` n'étaient écrites qu'à la façade ; `apply_name_settings` acceptait n'importe quelle valeur | la crate porte les bornes, publiques : `settings::NAME_MAX_BYTES_LOWEST` (1), `settings::NAME_MAX_BYTES_HIGHEST` (4096), `rules::INTERN_SHARDS_MIN` (1), avec `INTERN_SHARDS_MAX` (256) ; `apply_name_settings` ramène chaque valeur dans ses bornes ; la façade (L7) déclare les bornes des deux réglages avec ces constantes, sans les réécrire, et refuse une valeur hors bornes avant l'appel | §4, §9 |
| 2 | le compteur des octets de texte, écrit à chaque nouveau nom, partageait sa ligne de cache avec la limite lue à chaque `intern` | le compteur est seul sur sa ligne (`CacheAligned`) : un nouveau nom n'invalide plus la ligne que lisent les autres fils | §3.4 |
| 3 | dépendre de `t3dd_alloc` fait compiler le C de mimalloc pour iOS et Android dans l'étape `mobile-targets` de la CI, qui ne règle aucun compilateur Android | demande au lot d'outillage (`workspace.md` amendement 8) ; rien ne change dans ce design | — |

**Amendement 12 (2026-11-20, validé par DEC-233)** : ce que la conformité de `core-L4` a
trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | la réponse à Q-4 disait que toutes les collections de `t3dd_collections` acceptent une arène ; `BitSet` garde ses mots dans un `Vec` | la réponse est bornée : les tables (`FastMap`, `SeededMap`) acceptent une arène par `allocator-api2` ; `BitSet` est un conteneur durable de l'allocateur global, et celui qui s'en sert à chaque image le garde et le vide (sa capacité reste) au lieu de le recréer. Un paramètre d'allocateur en ferait un générique d'API publique entre crates (règle 07), sans gain tant qu'aucun usage chaud ne le demande | §2 (Q-4), §4 |
| 2 | des éléments publics n'étaient ni au §4 ni dans un amendement | entrent au §4 : `BitSet` et ses méthodes (`new`, `with_capacity`, `capacity`, `insert`, `remove`, `contains`, `clear`, `len`, `is_empty`, `iter` qui rend `Ones`, `union_with`, `intersect_with`, `difference_with`, `is_subset`, `is_disjoint`) ; `NameSettingsValues::with_rules` ; `codes::ALL` (même convention que `t3dd_base` et `t3dd_alloc`) ; les méthodes des files et anneaux : `SequencedRing::new`, `newest`, `capacity` ; `RingReader::get`, `read_after`, `newest`, `capacity` ; `BoundedQueue::new`, `push`, `pop`, `len`, `is_empty`, `capacity` ; `SpscRing::push`, `free_slots`, `is_abandoned`, `capacity` ; `SpscConsumer::pop`, `peek`, `len`, `is_empty`, `is_abandoned`, `capacity` | §4 |
| 3 | le bloc du §4 montrait encore `reader(&self) -> RingReader<'_, R>` et un `SpscRing` d'un seul type | le bloc suit l'amendement 10 : `RingReader<R>` sans durée de vie, `SpscRing` et `SpscConsumer` | §4 |
| 4 | la ligne `blake3` du §10 ne citait pas `cpufeatures`, que sa chaîne tire | ajoutée, MIT OR Apache-2.0, liste blanche | §10 |

**Amendement 13 (2026-11-20, validé par DEC-233)** : ce que le lot `core-L5` (le journal) a
précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | « une seule lecture » pour écarter un enregistrement | deux lectures relâchées (la porte du site et la version des niveaux) et un branchement ; une seule lecture demanderait une liste des sites, qui allouerait à la première écriture d'un site, parfois en pleine image. `bench/journal` (L9) vérifie la cible de 2 ns | §3.5 |
| 2 | le niveau d'un site avant le gel des canaux n'était pas dit | avant le gel, un site prend le niveau des canaux non déclarés (`unlisted_level`) : info pour un hôte sans fenêtre et pour l'éditeur, warning pour un jeu livré | §3.5, §9 |
| 3 | des éléments publics et deux signatures n'étaient pas au §4 | `read_after` rend un `ReadReport` (dernier numéro lu, manqués, livrés) ; `set_idle_waker` rend un `Result` et refuse un second appel (`journal.idle_waker_already_set`). Entrent au §4 : `JournalSite`, `JournalLevel`, `LEVEL_COUNT`, `JournalError`, `codes::ALL`, `ChannelDeclaration`, `JournalChannel`, `freeze_channels`, `set_channel_level`, `channels`, `JOURNAL_CHANNEL`, `JournalSettingsValues`, `apply_journal_settings`, les défauts et bornes de `settings`, `rules::journal_budget_rule`, `any_ring_pending`, `drain`, `DrainReport`, `RecordObserver`, `set_record_observer`, `set_record_subscribers`, `set_journal_file`, `JournalEntry`, `JournalGap`, `JournalFilter`, `SubjectFilter`, `JournalSink`, `clear`, `read_mark`, `newest_sequence`, `RECORD_BYTES` ; cachés et réservés à la macro : `write_record`, `write_record_about`, `format_marks`, `journal_level!` | §4 |
| 4 | les dépendances de `t3dd_journal` au §3.1 | base, alloc (`CacheAligned`, mémoire permise pour le budget par défaut), collections ; `boxcar`. Aucune crate n'entre dans le graphe | §3.1, §10 |
| 5 | « 0,1 % » de la mémoire pour le budget | un 1024e, ce que donnent les exemples du §9 (96 Mio pour 96 Gio) ; un fil reçoit toujours un anneau au minimum, même au-delà du budget, et le journal le dit | §3.5, §9 |
| 6 | l'ordre entre fils au vidage n'était pas dit | le vidage ne prend que les enregistrements antérieurs à l'instant lu à son début : l'ordre entre fils est garanti et la durée d'un vidage est bornée | §3.5 |
| 7 | la forme d'un trou dans l'historique | un trou est un enregistrement numéroté, sans site, avec un compte par niveau, daté du vidage ; les pertes d'un fil terminé sans anneau sont comptées au fil 0 | §3.5 |
| 8 | le sujet d'un enregistrement | la macro prend `subject = h, tick = t`, ensemble ; le sujet est écrit comme un handle. `t3dd_base` offre `EncodedArgs::without_leading(n)`, qui rend les arguments sans les `n` premiers, pour que la disposition des étiquettes ne soit connue qu'à un endroit ; L5 l'écrit dans `crates/t3dd_base/src/args.rs`, avec son test | §3.5, §4 |
| 9 | une écriture faite pendant que la boucle s'arme pouvait ne réveiller personne | la fenêtre est fermée : après la publication d'un enregistrement, l'écrivain pose la marque « en attente » par un échange (une opération atomique par écriture gardée, sur une ligne que le fil tient d'habitude seul ; le service l'efface par un échange Acquire avant de regarder l'anneau) ; seulement quand l'échange rend « pas en attente », il pose une barrière complète puis lit « réveil armé ». Le conducteur arme, pose une barrière complète, puis relit `any_ring_pending()` et ne dort pas s'il reste un enregistrement. Tout réveilleur passe par une seule fonction, qui pose la barrière avant de lire « réveil armé ». Un fil qui se termine marque son anneau (`ended`, écrit en dernier) et réveille la boucle. `bench/journal` (L9) chiffre l'échange | §3.5 ; `frame.md` §3.5 |
| 10 | le sujet acceptait n'importe quelle valeur, que la lecture ne savait montrer que si c'était un handle | le sujet est typé : la macro le convertit en `RawHandle` (un handle de `t3dd_base` et ses formes typées) ; une autre valeur ne compile pas | §3.5, §4 |
| 11 | `{nom}` ou `{:?}` comptaient comme une marque que la lecture ne remplit jamais | seule `{}` est une marque ; toute autre accolade est refusée à la compilation (`{{` et `}}` écrivent une accolade) | §3.5 |
| 12 | la lecture de l'historique relisait l'anneau numéro par numéro et comparait le texte du canal | `t3dd_collections` offre une lecture bornée, `RingReader::read_after_while`, dont la visite rend `ControlFlow` : seul endroit de la fenêtre « plus ancien, manqués » ; le filtre de canal compare le rang du canal. L5 l'écrit dans `crates/t3dd_collections/src/sequenced.rs`, avec son test | §3.4, §3.5, §4 |

**Amendement 14 (2026-11-20, validé par DEC-233)** : ce que le lot `core-L8` (le projet) a
précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | la façon dont une crate de module expose sa définition n'était pas dite | chaque crate de module expose `pub static MODULE: ModuleDefinition` ; la liste générée la nomme `&<crate>::MODULE`. L6 le suit | §3.6, §4 |
| 2 | la partie « catalogue d'API » de `LoadFingerprint` n'était pas définie | jusqu'à P7, c'est l'empreinte de l'entrée du module dans le catalogue (nom, crate, version, hôtes, plateformes, domaines, `requires`, `provides`, `needs`, `reloadable`) ; la partie « options de build » est l'empreinte de la cible et des options de la crate du module. P7 l'étend aux commandes, réglages et composants déclarés | §3.16 |
| 3 | les marques de construction sous `cfg` doublent à chaque option du jeu qui change le graphe, sans plafond | un réglage `project.build_mark.max_variants` (défaut 64, de 1 à 4096) : au-delà, la génération refuse avec `project.too_many_build_variants`, en nommant les options en cause ; une marque « non générée » de repli reste, que `check_presence` refuse | §3.6, §9 |
| 4 | `t3dd_scene::scan_types` n'existe pas encore | les conseils prennent un lecteur de scènes injecté, le trait `SceneTypeScanner` ; l'outil (`commandes-L6`) y branche `scan_types` | §3.10, §4 |
| 5 | l'écriture des fichiers du projet n'avait pas de forme | le trait `ProjectWriter` ; l'outil l'implémente avec `PersistCtx::replace_file`, qui garde la copie | §4 |
| 6 | le §10 ne listait rien pour `t3dd_project` | `serde_json` (lecture de `cargo metadata`), `toml_edit` (édition du manifeste qui garde les commentaires), `t3dd_alloc` (`AllocatorChoice`) : trois clés déjà au workspace | §10 |
| 7 | les programmes `cargo` et `rustc` étaient des constantes | deux réglages, `project.cargo.program` et `project.rustc.program` (défaut : le nom, cherché sur le chemin de recherche), comme `project.vcs.program` | §9 |
| 8 | les lignes du `.gitignore` et des fins de ligne d'un nouveau projet | `.t3dd/`, `target/`, `*.t3dd-writing` ; `* text=auto eol=lf`. Les caches de cuisson (P4) et de shaders (P2) s'ajoutent avec leur chantier | §3.15 |
| 9 | `project.module.check` ne contrôle pas encore qu'un module ne prend pas un domaine du socle ou de l'outil | report : le contrôle lit `CORE_DOMAINS` et `TOOL_DOMAINS` de `t3dd_command` dans une passe de L8 faite après `commandes-L1` ; d'ici là, il contrôle qu'un domaine n'a qu'un module | §3.6 |
| 10 | Git LFS caché par un chemin de recherche vide dans `lfs_missing_is_reported` | sous Windows, le lanceur de Git peut ajouter ses dossiers ; si la CI de la porte le montre, le test passe par `project.vcs.program` vers un programme d'essai | §12 |
| 11 | la règle « `auto` = l'allocateur du système sur iOS, Android et WebAssembly » était recopiée dans `t3dd_project` | `t3dd_alloc` offre une fonction publique qui donne le choix de l'allocateur pour un système cible ; la liste générée et la marque l'appellent. L8 l'écrit dans `crates/t3dd_alloc/src/allocator.rs` | §3.2, §4 |
| 12 | la preuve de présence lisait le binaire entier en mémoire | lecture par blocs qui se chevauchent, recherche par `memchr::memmem` (déjà au workspace) ; `memchr` s'ajoute aux dépendances de `t3dd_project` au §10 | §3.6, §10 |
| 13 | le profil de lancement du `main.rs` d'un nouveau jeu n'était pas dit | il suit la sortie : `t3dd-development` donne `HostProfile::Development`, les sorties « test » et « production » `HostProfile::ShippedGame` | §3.2 |
| 14 | la marque comptait les features que `cargo metadata` réunit pour les dépendances de test et de build | le graphe de chaque compilation vient de `cargo tree --edges normal` ; la description de `cargo metadata`, demandée avec toutes les features, ne sert qu'à reconnaître les paquets. Un module lié seulement de façon indirecte, que le code du jeu ne peut pas nommer, est refusé (`project.module_indirect`) avec le conseil `project.module.add` | §3.6 |
| 15 | une écriture du manifeste suivie d'un échec de la génération laissait le projet à moitié changé | le manifeste reprend son ancien texte ; `project.create` calcule tout sur une copie du jeu, puis écrit à la fin ; git absent ou Git LFS qui ne s'installe pas sont des avertissements (`project.vcs_unavailable`, `project.vcs_lfs_install_failed`) | §3.6, §3.15 |
| 16 | `project.vcs.status` interrogeait git deux fois (l'état, puis la préparation à blanc) | `VersionProvider::prepare` à blanc rend aussi le `VcsStatus` : une seule inspection du dépôt par commande | §3.15, §4 |
| 17 | un projet rangé dans un dépôt existant recevait son propre `git init` ; une erreur de l'étape git après l'écriture des fichiers faisait échouer `project.create` | « pas de dépôt : `git init` » se lit « le projet n'est dans aucun dépôt » ; une fois les fichiers du projet écrits, une erreur de l'étape git est un avertissement, et git introuvable a son propre code et son conseil ; `Project` garde les faits de la cible, lus une fois | §3.15, §4 |
| 18 | le point 17 ne disait ni où poser le pilote de fusion et Git LFS, ni que faire d'un dossier ignoré par le dépôt qui l'entoure | un projet dans un dépôt est préparé dans ce dépôt (pilote de fusion, Git LFS), sans `git init` ; un projet que ce dépôt ignore (`git check-ignore`) compte comme hors de tout dépôt et reçoit son `git init`. « git introuvable » ne se dit que si le lancement échoue faute de programme et que le dossier du projet existe | §3.15 |
| 19 | la forme du résultat de `project.module.check` | `check` rend `Result<(), EngineError>` : les écarts sont dans les détails de l'erreur ; pas de `CheckReport` | §4, §9 |
| 20 | `check_presence` sur une marque d'une autre cible | une cible donnée par son triplet est recalculée pour la cible de la marque (le §9 le dit) ; une cible donnée par un fichier `.json` qui n'est pas celle du projet est refusée (`project.mark_other_target`), son chemin ne pouvant être retrouvé | §3.6, §9 |
| 21 | un jeu créé sous un workspace qui ne le liste pas, ou sous un dossier en lecture seule | la copie de travail va dans le dossier temporaire du système, sous un nom fixe tiré du chemin du jeu (une copie laissée par un arrêt brutal est effacée par la création suivante) ; cargo et rustc y tournent avec pour dossier courant le plus proche dossier existant du jeu, pour lire toute sa configuration. Une fois les fichiers écrits, la liste est régénérée sur le vrai jeu ; un échec est un avertissement qui nomme le workspace et dit d'ajouter le jeu à `members`. Un échec d'écriture du verrou (`Cargo.lock`) après les fichiers du projet est un avertissement | §3.15 |
| 22 | le retour en arrière ne remettait que le verrou du dossier du jeu | il remet le verrou du workspace du jeu (`cargo locate-project --workspace`), et seulement un fichier dont les octets ont changé ; les deux erreurs de remise sont gardées | §3.6 |
| 23 | `memory.allocator = mimalloc_v2` sans l'option `mimalloc-v2` de `t3dd_alloc` faisait échouer la construction du jeu | la génération le refuse (`project.allocator_unavailable`), en nommant l'option à allumer | §3.2 |

**Amendement 15 (2026-11-20, validé par DEC-233)** : ce que `ecs-L1` demande au socle.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `Rate` a un constructeur constant (`Rate::new_const`, ou `new` rendu `const` s'il le peut), pour qu'un format de code temporel fixe s'écrive dans une description de type | §4 |
| 2 | `NameKey::as_str` est une fonction constante, pour que l'empreinte de forme compte un espace couleur par son nom | §4 |

`ecs-L1` les écrit, dans `crates/t3dd_base/src/rate.rs` et `crates/t3dd_base/src/label.rs` seulement, avec leurs tests.

**Amendement 16 (2026-11-20, validé par DEC-233)** : ce que la conformité de `core-L5` a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4 : les codes `journal.observer_already_set`, `journal.thread_without_ring`, `journal.channels_already_frozen`, `journal.channel_declared_twice`, `journal.channel_unknown` ; `settings::level_for_host` ; cachés et réservés à la macro, le trait `SubjectHandle` et la macro `journal_site!` ; les méthodes de `JournalSite` (`new`, `is_enabled`, `level`, `channel`, `format`, `file`, `line`), de `JournalLevel` (`ALL`, `as_str`, `from_text`), `JournalFilter::ALL`, `JournalSettingsValues::with_rules`, les méthodes de `JournalChannel`, `JournalEntry` et `JournalGap`, et les champs de `ReadReport` et `DrainReport`. Les constantes de la règle du budget restent internes ; seule `rules::journal_budget_rule` est publique | §4 |
| 2 | le journal prend trois verrous, aucun sur le chemin d'un écrivain qui a son anneau ni dans une image : la remise au service du bout qui lit l'anneau d'un fil, à son inscription (relâché avant que l'anneau soit visible, jamais attendu) ; l'état du service, pris sans attendre par le vidage ; la demande de fichier | §3.5 |
| 3 | sans réglage appliqué, le premier anneau prend le plancher de la règle du budget au lieu de lire la mémoire permise dans le fil qui écrit ; la façade (L7) applique les réglages du journal avant de créer tout fil du moteur | §3.5, §3.7 |
| 4 | un fil sans anneau est noté par la constante publique `NO_THREAD` (0), qui porte aussi les pertes d'un fil terminé dans un trou | §3.5, §4 |
| 5 | les cases de l'anneau d'un écrivain sont alignées sur la ligne de cache (`RingSlot`, un enregistrement dans `CacheAligned`) : jamais deux enregistrements sur une ligne. Un anneau minimal qui fait dépasser le budget est dit par l'avis `RING_PAST_BUDGET` (warning, canal `journal`), à côté de l'avis « anneau réduit » | §3.5 |

**Amendement 17 (2026-11-20, validé par DEC-233)** : ce que la conformité de `core-L8` a trouvé. Le
statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entre au §4 la surface publique de `t3dd_project`, que l'outil `t3dd` (`commandes-L6`) appelle. Fonctions : `export_catalog`, `vcs_generate`, `vcs_status`, `allocator_for_target`, `allocator_line`, `target_name`, `command`. Méthodes : `NewProject::create` ; `Project::{new, with_target, target, generated_list, generate, add_module, remove_module, set_module_mark, check, check_presence, list_modules, describe_module, suggest, file_suggestions}` ; `RustTools::{target_facts, toolchain, host_triple}`. Types de résultat : `CreateReport`, `ChangeReport`, `ModuleChange`, `GenerateReport`, `GeneratedList`, `ListedModule`, `ComputedFingerprint`, `PresenceReport`, `SuggestReport`, `Suggestion`, `ModuleRow`, `ModuleDescription`, `VcsReport`, `VcsGenerateReport`, `VcsStatusReport`. Autres types : `BuildMarkText`, `ModuleCatalog`, `CatalogModule`, `EngineCrate`, `ExportReport`, `OnlyIn`, `Output`, `ListFilter`, `RustTools`, `TargetFacts`, `VcsSettings`, `VcsPlan`, `VcsStatus`, `MergeDriver`, `LfsState`, `CommandClass`, `ProjectCommand`, `GitProgram` (et son champ `search_path`), les traits `VersionProvider`, `SceneTypeScanner`, `ProjectWriter`. Le module `codes` et les constantes publiques (formats, noms de fichiers, défauts des réglages, `ENGINE_CRATES`, `MULTIPLAYER_OPTIONS`, `MERGE_DRIVER_*`, `MERGED_DOCUMENT_PATTERNS`). Dans `t3dd_alloc` : `AllocatorChoice::for_target` (le point 11 de l'amendement 14), `SYSTEM_ALLOCATOR_SYSTEMS` et `MIMALLOC_V2_OPTION` | §4 |
| 2 | entrent au §4 les codes d'erreur du domaine `project` : `io_failed`, `manifest_invalid`, `manifest_conflict`, `catalog_invalid`, `module_unknown`, `module_not_taken`, `module_taken_with_other_mark`, `module_required`, `module_indirect`, `only_in_widens`, `only_in_invalid`, `filter_invalid`, `domain_owned_twice`, `program_failed`, `program_output_invalid`, `list_stale`, `list_not_regenerated`, `mark_absent`, `mark_ambiguous`, `mark_invalid`, `mark_ungenerated`, `mark_value_unwritable`, `mark_other_target`, `presence_mismatch`, `too_many_build_variants`, `allocator_unavailable`, `already_exists`, `creation_running`, `name_invalid`, `file_exists`, `vcs_unavailable`, `vcs_program_missing`, `vcs_lfs_missing`, `vcs_lfs_install_failed` | §4 |
| 3 | deux créations du même jeu en même temps : la copie de travail est réservée par un fichier verrou voisin (`.<jeu>.t3dd-creating.lock`, `File::try_lock`), que le système libère si le processus meurt ; une seconde création est refusée (`project.creation_running`) sans toucher à la copie de l'autre ; une copie laissée par un arrêt brutal (verrou libre) est effacée | §3.15 |
| 4 | `t3dd_project`, outil jamais lié dans un hôte, lance ses programmes (`cargo tree` par jeu d'options, `cargo metadata`, `rustc`) en parallèle par `std::thread::scope`, au plus autant que `available_parallelism` lu sur la machine : des fils dédiés, hors de l'ordonnanceur, hors de toute image | §3.6, §5 |
| 5 | entrent au tableau « Constantes gardées en dur » du §9 : `MAX_MARK_BYTES` (64 Kio, limite du format de la marque), `READ_BLOCK_BYTES` (1 Mio, pas de lecture du binaire par un outil, hors image), `APART_NAME_HASH_BYTES` (8, longueur de l'empreinte dans le nom de la copie de travail) | §9 |
| 6 | `t3dd_project` dépend aussi de `t3dd_base` et de `t3dd_collections` (`ContentHash`) | §3.1, §10 |
| 7 | le catalogue des modules (`t3dd.modules.v1`) porte aussi les tables `[[engine-crate]]` : où vivent les quatre crates que tout jeu nomme (`ENGINE_CRATES`) | §3.6 |

**Amendement 18 (2026-11-20, validé par DEC-233)** : ce que `ordonnanceur-L1` demande au socle.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `NameKey::new` est une fonction constante, pour qu'un nom connu à la compilation soit vérifié à la compilation (`t3dd_topology` en tire le nom de repli d'un niveau) ; les règles du nom ne changent pas, et la longueur tient dans un octet, vérifiée à la compilation | §4 |
| 2 | `t3dd_base::noise` porte la règle du bruit des mesures (DEC-103), écrite par `ordonnanceur-L1` (`ordonnanceur.md` amendements 3 et 4) | §4 |

**Amendement 19 (2026-11-23, validé par DEC-233)** : ce que `ecs-L3` demande au socle.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un propriétaire de blocs hors de `t3dd_alloc` (le monde de l'ECS) compte ses blocs dans son compte : `MemoryAccount` rend publiques `block_taken` et `block_given_back` (un compte par bloc, jamais par valeur), si `t3dd_alloc` n'offre pas déjà un chemin compté pour des blocs ; `ecs-L3` l'écrit, dans `crates/t3dd_alloc/src/account.rs` seulement | §3.3, §4 |

**Amendement 20 (2026-11-23, validé par DEC-233)** : ce que la relecture d'`ecs-L2` demande au socle.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `ColorSpace::parse`, `PhotometricUnit::parse` et la vérification d'un format de code temporel (`TimecodeFormat`) sont des fonctions constantes de `t3dd_base` : la dérivation et la réflexion les appellent au lieu de recopier leurs règles (le préfixe `named:` reste privé) ; `ecs-L2` l'écrit, dans `crates/t3dd_base/src/label.rs` et `timecode.rs` seulement | §4 |


**Amendement 21 (2026-11-23, validé par DEC-233)** : ce que le lot `web-target` des crates centrales a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | dans le navigateur (`all(target_arch = "wasm32", target_os = "unknown")`), la date du monde vient d'une source donnée par l'hôte : `UtcClock::set_host_source(read: fn() -> UtcTime) -> bool`, appelée une fois (une seconde source est refusée, la première reste) ; tant qu'aucune n'est donnée, `now()` rend l'époque (`UtcTime(0)`) ; `WallClock::sample` marque alors sa lecture `WallSource::Given`. P8b choisit comment la page lit la date | §3.3, §3.16 point 8, §4 |
| 2 | dans le navigateur, `journal.file` n'ouvre aucun fichier : la demande est refusée et dite dans le journal, par le chemin d'un fichier qu'on ne peut pas ouvrir ; le journal d'une page part vers la console par l'observateur des enregistrements | §3.5, table « Export web » |
| 3 | WASI (WebAssembly hors navigateur) garde l'horloge et les fichiers du système : la condition du navigateur est celle de `MonotonicClock`, pas `target_family = "wasm"` | §3.3, §3.5 |

**Amendement 22 (2026-11-23, validé par DEC-233)** : ce que la conformité de `reglages-L1` a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `t3dd_base::NAME_MAX_BYTES: usize = 64`, à côté de `is_name_segment` : la longueur maximale d'un nom de la grammaire commune (`commandes.md` §9.3), à un seul endroit pour toutes les crates ; écrite par le lot `reglages-L1`, son premier usager, dans `t3dd_base/src/label.rs` (seule retouche hors de sa crate) | §3.1, §4 |
| 2 | à trancher en P8b : avant toute source donnée par l'hôte, `WallClock::sample` rend l'époque marquée `given` comme une vraie date (amendement 21 point 1) ; un état distinct ou `utc()` qui rend `None` tant que rien n'est donné | §3.3 |

**Amendement 23 (2026-11-24, validé par DEC-233)** : ce que la correction d'un test instable de `t3dd_project` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | précise l'amendement 17 point 3 : une création qui finit efface son fichier verrou avant de le relâcher. Une création qui ouvre ce fichier au même instant pourrait tenir un verrou sur un fichier effacé pendant qu'une troisième en crée un neuf, ou être refusée par la copie passagère que reçoit un programme lancé à ce moment. Donc, une fois le verrou pris ou refusé, la création vérifie que le chemin désigne toujours le fichier qu'elle a ouvert, et recommence sinon (au plus `LOCK_REOPEN_TRIES` = 8 fois, constante gardée en dur au §9 : chaque reprise suppose qu'une autre création du même jeu a fini entre l'ouverture et la vérification ; huit d'affilée ne se voient pas en pratique). Unix : même appareil et même numéro de fichier (`std::os::unix::fs::MetadataExt`). Windows : le fichier verrou s'ouvre sans partage de suppression (`std::os::windows::fs::OpenOptionsExt::share_mode`), si bien qu'il ne peut pas être effacé tant qu'une autre création le tient ouvert ; la création qui finit relâche d'abord, puis efface, et si l'effacement est refusé le fichier reste à la création qui le tient. Aucun `unsafe` | §3.15, §9 |
| 2 | la réservation distingue deux échecs : la place ne peut pas être écrite (fichier verrou impossible à ouvrir pour une autre raison qu'un effacement en cours, dossier ou fichier impossible à créer, système qui ne sait pas verrouiller) : la copie part à l'écart, dans le dossier temporaire ; une autre création tient la place, ou le verrou échoue autrement : la création s'arrête (`project.creation_running` ou l'erreur d'entrée-sortie). Windows : une ouverture refusée pour violation de partage pendant un effacement compte comme un fichier qui a bougé (reprise) | §3.15 |
| 3 | précise le point 2 : « ne sait pas verrouiller » se lit à la sorte `Unsupported` et aux codes du système nommés par plateforme (`ENOLCK` ; sous Windows `ERROR_INVALID_FUNCTION`, `ERROR_NOT_SUPPORTED`) ; sous Windows, un « accès refusé » à l'ouverture pendant un effacement est aussi une reprise, et s'il revient à chaque ouverture la place ne peut pas être écrite (copie à l'écart) ; sur un volume qui ne verrouille pas (réponse `Unsupported`, ou sous Windows, qui refuse l'effacement d'un fichier tenu), le fichier verrou créé est effacé avant le départ à l'écart ; après un code passager comme `ENOLCK` sous Unix, il est laissé (une autre création peut le tenir) | §3.15 |

**Amendement 24 (2026-11-26, validé par DEC-233 et DEC-236)** : ce que l'audit « tout est réglable » du code fusionné (socle, projet, 2026-11-26) et `reglages.md` amendement 19 demandent au socle. Le mainteneur : « je veux pas de valeurs en dur » ; tout est levé avant la fusion de `core-LT5` (DEC-236). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **les défauts et bornes du socle suivent `reglages.md` amendement 19 point 7** : les amendements 9 point 1, 10 point 6, 11 point 1, 13 point 3 et 16 point 1 se lisent ainsi : chaque `DEFAULT_*` de `t3dd_alloc`, `t3dd_journal`, `t3dd_collections` porte la phrase `Setting default (<clé>):`, chaque `*_LOWEST`, `*_HIGHEST`, `*_MIN`, `*_MAX` d'un réglage la phrase `Setting bound (<clé>):` ; `with_rules` ne lit que ces constantes ; la déclaration `EngineCoreSettings` de la façade les nomme dans ses attributs, sans copie. Raison : un défaut une fois, lisible par la crate qui ne voit pas le registre. Lots : `levee-alloc`, `levee-journal-collections-profiling` ; `core-L7` déclare | §4, §9 |
| 2 | **les facteurs des règles dérivées deviennent des réglages** (`reglages.md` amendement 19 point 3) : quatre pages de `memory.arena.initial_bytes` et de `memory.pool.default_block_bytes`, 128 pages et 2 Mio de `memory.block.direct_min_bytes`, 100 ms de `memory.release.nudge_delay_ms`, 1/8 et 1 000 Mio de `memory.pressure.available_warning_bytes`, 1/20 et 400 Mio de `memory.pressure.available_critical_bytes`, 1/1 024, 1 Mio et 256 Mio de `journal.rings_max_bytes` (table ci-dessous). Les règles de `t3dd_alloc::rules` et `t3dd_journal::rules` prennent ces facteurs en paramètres ; leurs défauts sont des constantes `Setting default` ; la règle dérivée de la façade lit les faits et ces réglages (`reads = [...]`). Raison : une part ou un plafond règle un comportement. Lots : `levee-alloc`, `levee-journal-collections-profiling` ; `core-L7` | §3.3, §9 |
| 3 | (audit É7, `reglages.md` amendement 19 point 12) la mémoire physique illisible (amendement 8 point 5) : le fait `memory.total_bytes` est dit absent, et les règles qui le lisent prennent `memory.unread_total_bytes` (2 Gio, table ci-dessous) ; `FALLBACK_TOTAL_BYTES` devient sa constante `Setting default`. La page illisible garde son repli de 4 Kio, `Fixed (standard)` : la plus petite page des systèmes visés, dont l'arrondi ne coûte jamais. Lot : `levee-alloc` | §3.4, §9 |
| 4 | (É4) le plafond de classe ne relève plus le budget en silence : la borne basse de `memory.budget.class_cap_bytes` est celle de `memory.budget_bytes` (64 Mio, la même constante `Setting bound`), et `memory_budget_rule` ne ramène plus rien ; les défauts par classe (`handheld` 2 Gio, `tablet` 1 Gio, `phone` 768 Mio, `browser` 512 Mio) sont une table `Setting default (memory.budget.class_cap_bytes):` par classe. Raison : REG-6, REG-14. Lots : `levee-alloc` ; `core-L7` | §9 |
| 5 | (É5, É11, `reglages.md` amendement 19 point 14) `apply_memory_settings`, `apply_journal_settings` et `apply_name_settings` reçoivent des valeurs contrôlées par le registre et n'en ramènent aucune ; les bornes recopiées (`pressure.rs` `.max(1.0)`, `journal/settings.rs` dans `apply`, `names.rs` aux lignes du `clamp`) disparaissent. Raison : les trois portes se conduisent pareil, une borne à un endroit. Lots : `levee-alloc`, `levee-journal-collections-profiling` | §4 |
| 6 | (É6) `name.max_bytes` prend effet au prochain internement (immédiat), comme le code le fait ; la ligne du §9 dit « immédiat » au lieu de `reload(host)`. Raison : le code fait mieux que le texte, sans coût (un atomique lu à l'internement). Lot : `core-L7` (la déclaration), aucun code | §9 |
| 7 | (É8) `ZONE_TEXT_MAX_BYTES` devient le réglage de build `profiling.zone_text_max_bytes` (table ci-dessous), lu par `option_env!("T3DD_PROFILING_ZONE_TEXT_MAX_BYTES")` avec sa constante `Setting default` (`reglages.md` amendement 19 point 10) ; les options `instrumentation`, `instrumentation-on-demand` et `sink-platform` de `t3dd_profiling` sont déclarées comme réglages de build (`profiling.instrumentation`, `profiling.instrumentation_on_demand`, `profiling.sink_platform`), lisibles par `setting.get`. Lots : `levee-journal-collections-profiling` (exception : `crates/t3dd_profiling/src/lib.rs`, fichier de `core-LT`) ; `core-L7` déclare | §3.13, §9 |
| 8 | (É9) les deux facteurs de la règle du bruit de `t3dd_base::noise` (2 écarts interquartiles, 1,5 pas d'horloge, DEC-103), lus en marche par la topologie et l'ordonnanceur, deviennent les réglages `task.noise.iqrs` et `task.noise.clock_steps` (`ordonnanceur.md` amendement 26) ; les fonctions de `noise.rs` prennent une `NoiseRule { iqrs, clock_steps }`, et `NOISE_IQRS`, `ONE_STEP_FACTOR` deviennent leurs constantes `Setting default`. Lot : `levee-tasks` (exception : `crates/t3dd_base/src/noise.rs`, qu'aucun autre lot de levée ne touche) | §3.1, §4 |
| 9 | **les unités communes, une fois, dans `t3dd_base`** (audit É10 ; `commandes.md`, `frame.md`, `reglages.md` le demandent) : `NS_PER_US`, `NS_PER_MS`, `NS_PER_SECOND`, `MS_PER_SECOND`, `PERMILLE` (millièmes), `KIB`, `MIB`, `GIB` publics, `Fixed (math)`, et la plus grande partie entière d'une `Rate` (`Rate::WHOLE_MAX`) publique ; chaque crate retire sa copie dans son lot de levée. `wall.rs` emploie `YEARS_PER_LEAP`, `YEARS_PER_CENTURY`, `YEARS_PER_ERA` au lieu des nombres ; les 32 chiffres d'un entier de 128 bits (`text.rs`) sont nommés. Raison : ce qui est commun vit dans le socle, à un seul endroit. Lot : `levee-base` (publie) ; chaque `levee-*` (reprend) | §4 |
| 10 | les constantes du socle reçoivent la phrase `Fixed (<sorte>):` avec la sorte et la raison de l'audit (104 dans `t3dd_base`, 21 dans `t3dd_alloc`, 36 dans `t3dd_math`, 8 dans `t3dd_journal`, 7 dans `t3dd_collections`, 6 dans `t3dd_profiling`). Dans `t3dd_math`, une longueur de tableau dans un type (`[f32; 3]`, `[f32; 16]`) passe par une constante de dimension, une par dimension, à un seul endroit de la crate (`AXES`, `MAT4_TERMS`…), et le demi d'une formule (`0.5`) par `HALF`, `Fixed (math)` ; les indices et décalages restent tels quels (`reglages.md` amendement 19 point 1). Lots : `levee-base`, `levee-alloc`, `levee-math`, `levee-journal-collections-profiling` | §3.15 |
| 11 | (É12) conforme sous le point 1 : `t3dd_tasks` qui appelle `arena_initial_rule` avec la constante `Setting default (memory.arena.initial_pages)` et `t3dd_project` qui lit `Setting default (memory.allocator)` lisent la source unique ; la façade remplit l'ordonnanceur de la valeur résolue. `WorkerArena::set_policy`, que personne n'appelle, est appelé par le propriétaire des arènes à chaque changement de `memory.arena.retention` ou `memory.arena.high_water_window_s`, au repos de chaque worker (`Scheduler::apply`). Lots : `levee-alloc` (signature de la règle, exception : la ligne d'appel et sa ligne `use` dans `crates/t3dd_tasks/src/participant/scheduler.rs`, où l'appel se trouve) ; `levee-tasks` (`set_policy`) | §3.4, §4 |
| 12 | `memory.pool.layout` a son champ dans `MemorySettingsValues` (défaut `DEFAULT_POOL_LAYOUT`, constante `Setting default`) ; chaque propriétaire de pool construit son `PoolSizing` depuis ces valeurs. Raison : un réglage du §9 qu'aucune valeur ne portait. Lots : `levee-alloc` ; `core-L7` (valeurs à clé par pool) | §4, §9 |
| 13 | **`t3dd_project` déclare ses réglages lui-même** (`reglages.md` amendement 19 point 8) : `#[derive(Settings)]` sur `VcsSettings`, `RustTools` et les réglages du projet, défauts dans les attributs, dépendance `t3dd_settings` ajoutée (aucun cycle) ; les `DEFAULT_*` disparaissent ; l'outil `t3dd` (`commandes-L6`) inscrit l'ensemble. Le §9 gagne les lignes de `project.build_mark.max_variants`, `project.cargo.program` et `project.rustc.program` (amendement 14 points 3 et 7, jusqu'ici sans ligne). Lot : `levee-project` | §9 |
| 14 | `READ_BLOCK_BYTES` et `LOCK_REOPEN_TRIES` deviennent les réglages `project.presence.read_block_bytes` et `project.create.lock_reopen_tries` (table ci-dessous) ; leurs lignes sortent du tableau « Constantes gardées en dur ». Raison : une taille qui joue sur le coût et un nombre d'essais (`reglages.md` amendement 19 points 3 et 11). Lot : `levee-project` | §9 |
| 15 | (audit scène et projet, écart 6) `project.build_mark.max_variants` n'est plus ramené en silence : la valeur passe par le contrôle de la déclaration, et `Project::new` refuse hors bornes avec la plage (code de refus de `reglages.md` pour une valeur hors bornes). Lot : `levee-project` | §9 |
| 16 | (écart 1 de `core-L8`) **la marque de construction lit les textes, elle ne les suppose plus** : elle lit l'option `descriptions` de `t3dd_reflect` dans le graphe résolu, comme `rollback`, `paired-tracks` et `replication` ; `project.create`, `project.module.add`, `remove` et `set` écrivent dans l'option `t3dd-test` du jeu l'activation `<dépendance>/descriptions` de chaque dépendance du moteur du jeu qui offre l'option `descriptions` (lue au catalogue du moteur) ; la façade gagne cette option, qui allume celle de `t3dd_reflect` (`core-L7`). Test `test_output_without_descriptions_reads_absent`. Raison : une sortie « test » se disait « textes présents » quand ils étaient absents. Lots : `levee-project` ; `core-L7` (option de la façade) | §3.2, §3.6 |
| 17 | `GAME_EDITION` n'est plus une copie : l'édition d'un jeu neuf est lue dans le manifeste du moteur (`[workspace.package] edition`), que `project.create` lit déjà pour le catalogue ; un test la compare au manifeste. Lot : `levee-project` | §3.2 |
| 18 | la façade déclare comme réglages de build, lisibles par `setting.get` (écrire rend `setting.build_time`) : `math.deterministic`, `memory.allocator`, `reflect.descriptions` (`ecs.md` §9 ; aucun lot ne l'avait), `profiling.*` du point 7, et les réglages de build de `t3dd_reflect` et `t3dd_command` (`ecs.md` amendement 25, `commandes.md` amendement 32). Lot : `core-L7` | §3.13, §9 |
| 19 | ce que `core-L7` déclare et inscrit : `EngineCoreSettings` (socle, avec les réglages neufs ci-dessous) et `CommandCoreSettings` nomment les constantes `Setting default` et `Setting bound` ; la façade **inscrit** les ensembles que chaque crate déclare elle-même (`task.*`, `ecs.*`, `frame.*`, `scene.*`, `mcp.*`, `project.*`) sans en déclarer un réglage. Sa coupe éventuelle en deux lots (registre d'abord) est une question posée au mainteneur (`docs/plan/P1-lots.md`) | §14 |
| 20 | exceptions de fichiers des lots de levée (`docs/plan/P1-lots.md`, lots `levee-*`) : `crates/t3dd_base/**` sauf `noise.rs` (`levee-base`) ; `crates/t3dd_math/**` (`levee-math`) ; `crates/t3dd_alloc/**` (`levee-alloc`) ; `crates/t3dd_journal/**`, `crates/t3dd_collections/**`, `crates/t3dd_profiling/src/**` (`levee-journal-collections-profiling`) ; `crates/t3dd_project/**` (`levee-project`) ; chacun lance `dev.hardcoded.check` sur ses fichiers avant de rendre la main | §14 |
| 21 | (précision du point 10, relevée par `levee-reflect`) **les dimensions de `t3dd_math` sont publiques** : `AXES`, `VEC4_AXES`, `QUAT_PARTS`, `MAT3_TERMS`, `MAT4_TERMS`, `AFFINE_COLUMNS`, `AFFINE_TERMS`, `PLANE_TERMS`, `SPHERE_TERMS` et `FRUSTUM_PLANES` sont réexportées à la racine de la crate, puisque ses signatures publiques les portent (`WorldPosition::to_array`, les tableaux des matrices) ; une autre crate qui écrit le type d'un tel tableau lit la constante (`[f64; t3dd_math::AXES]`), jamais le nombre. `HALF` reste interne. Une longueur propre à un seul module (le bloc du générateur dans `draw.rs`, les largeurs de paquets dans `lanes.rs`) reste dans ce module, écrite une fois. Raison : les maths viennent de `t3dd_math`, et de là seulement. Lots : `levee-math` (publie) ; `levee-reflect` et les suivants (lisent) | §4 |
| 22 | (relevé par `levee-reflect`) **`t3dd_base` publie `FieldPath::step_bytes(rank)`**, les octets qu'un pas de ce rang prend dans un chemin ; `push` et elle partagent le même calcul, et un test compare son résultat aux octets que `push` ajoute. `t3dd_reflect` retire sa copie du calcul (`path.rs`), qui répétait les sept bits par octet de l'encodage. Raison : l'encodage d'un chemin de champ vit dans le socle, à un seul endroit. Lots : `levee-base` (publie) ; `levee-reflect` (lit) | §4 |
| 23 | (conformité de `levee-base`) `HINT_MAX_WHOLE_DIGITS` et `HINT_MAX_FRACTION_DIGITS` (10 et 24 chiffres, l'aide d'une cadence décimale) disparaissent avec leur garde : `decimal_hint` calcule déjà chaque opération en vérifié, et un dépassement rend déjà « pas d'aide » ; la limite devient la capacité du calcul sur 128 bits, sans nombre écrit. Effet : une décimale que le partage 10 + 24 écartait et que le calcul sait traiter reçoit son aide. Tests : une décimale de 40 chiffres n'a pas d'aide ; une décimale que l'ancienne garde écartait a la sienne. Raison : le partage était un choix, pas une structure, et un réglage n'aurait servi à personne. Le message de `RatePeriodUnderNs` lit `Rate::WHOLE_MAX` au lieu d'en recopier la valeur ; une longueur de texte faite des chiffres décimaux d'un type se tire du type (une fonction `const` de `text.rs`, écrite une fois). Les numéros d'`ArgKind` restent écrits (`reglages.md` amendement 19 point 31). Lot : `levee-base` | §4 |
| 24 | (conformité de `levee-math`, précision du point 21) `draw::BLOCK_WORDS`, la longueur du bloc que rend la fonction publique `draw::block`, est publique dans son module, avec un test qui la fige et la compare à la longueur rendue ; `t3dd_ecs` la lit au lieu d'écrire 4 (`src/resource/mod.rs` : `levee-ecs-b` ; `src/identity/cell_key.rs` : `levee-ecs-a`). Le paquet `WideF64` reste un choix d'algorithme, pas un nombre : sa largeur se tire du type, ses résultats ne dépendent pas d'elle, et le choix du type se reverra à la mesure d'une autre machine (DEC-148). Lot : `levee-math` | §4 |
| 25 | (dixième tour de relecture d'`ecs-L6a`, `ecs.md` amendement 24 point 6 : « un type qui n'expose aucun accesseur le demande à `core.md` par amendement ») **`NameKey::padded_bytes()`** rend les 31 octets sur place de la clé, des zéros après le texte : deux clés égales ont les mêmes octets, et inversement (un nom ne contient jamais d'octet nul). `SameBits` de `t3dd_ecs` compare ce bloc de taille fixe, sans branche, au lieu de passer par `as_str`, qui revérifie l'UTF-8 des deux textes à chaque comparaison (DEC-080). Un test : deux clés sont égales si et seulement si leurs blocs le sont. Exception de fichier : `ecs-L6a` ajoute cet accesseur et son test dans `crates/t3dd_base/src/label.rs`, et rien d'autre dans `t3dd_base` | §4 |
| 26 | (conformité de `levee-alloc`) (a) une borne que la crate ne lit ni ne contrôle s'écrit une seule fois, dans les attributs de la déclaration de la façade, sans constante `Setting bound` : `t3dd_alloc` n'a de constante `Setting bound` que pour ce que son code lit ou refuse (précision du point 1), plus `BUDGET_BYTES_LOWEST`, que le point 4 garde parce que deux déclarations de la façade la lisent (la borne basse de `memory.budget_bytes` et celle de `memory.budget.class_cap_bytes`). (b) `PressureWatcher::new` et `apply_settings`, ouverts au code sans registre, refusent une valeur hors plage par un `Result` qui cite la plage, avec leurs constantes `Setting bound` (`reglages.md` amendement 19 point 14 : ni `clamp` ni silence) ; de même `PoolLimits::for_type` ne relève plus en silence `memory.pool.max_bytes` jusqu'aux blocs de départ : il refuse avec la plage. (c) `TAGS_PER_PAGE` reste `Fixed (structure)` : le partage des 16 bits d'une étiquette en page et en place, une largeur de champ de bits (amendement 19 point 11). (d) Les trois codes de l'octet de pression sont une énumération aux numéros écrits sous une phrase `Fixed` (amendement 19 point 31). (e) La ligne de cache illisible : le fait `cpu.cache_line_bytes` est dit absent, comme `memory.total_bytes` (point 3) ; `CACHE_ALIGNMENT_BYTES`, l'alignement compilé des types du moteur, reste `Fixed (structure)` et n'est plus publié comme un fait lu. (f) `PREFAULT_OFF_ON`, la liste des systèmes où `memory.prefault` part éteint (§9 ; la première rédaction de ce point disait l'inverse, corrigé sur le relevé de `levee-alloc`), porte `Setting default (memory.prefault):`. (g) La ligne du §9 de `memory.budget.class_cap_bytes` se lit avec la borne basse de 64 Mio du point 4. Lot : `levee-alloc` | §4, §9 |
| 27 | (`reglages.md` amendement 19 point 34) **`t3dd_base` publie l'aide des réglages de build numériques** : `BuildSetting` et sa lecture `const`, la macro qui écrit `option_env!` une fois, le refus à la compilation avec la clé, la variable et la plage. Tests : le défaut sans variable, une valeur dans les bornes, le refus hors bornes et pour un texte qui n'est pas un entier, le nom de variable tiré de la clé. Lot : `levee-base` | §4 |
| 28 | (conformité finale de `levee-base` : le code était en avance sur le design) **l'interface publique de l'aide des réglages de build** (précision du point 27, §4). `BuildSetting` : `Copy`, champs privés (clé, variable, défaut, bornes, valeur lue), tout en `u64`. `BuildSetting::declare(key, variable, given: Option<&str>, default, (least, most)) -> Result<BuildSetting, BuildSettingRefusal>`, `const` : la forme qui rend le refus à l'exécution, pour les tests. `BuildSetting::read(…) -> BuildSetting`, `const` : un refus y panique, donc arrête la compilation dans une constante ; c'est ce qu'appelle la macro. Les lectures : `value()`, `key()`, `variable()`, `default()`, `bounds()`, et **`value_u32()`, `value_usize()`** (`const`, pour une crate qui garde sa valeur compilée dans une largeur plus petite ; **la largeur se juge sur la borne haute déclarée, pas sur la valeur reçue** : si la borne haute ne tient pas dans la largeur de la cible, la lecture panique, donc arrête la compilation, quelle que soit la valeur, avec un message qui nomme la clé, la variable, la largeur et la borne ; une valeur permise compile ainsi sur toute cible, et une crate dont la borne dépasse un `usize` de 32 bits le voit dès qu'elle compile pour cette cible, pas le jour où un projet règle une grande valeur ; jamais un `as` laissé seul dans la crate qui lit). `BuildSettingFault`, énumération publique : `KeyNotAName`, `VariableNotOfKey`, `DefaultOutside`, `NotWhole`, `Outside(u64)`, `Above`, et `PastWidth` (la borne haute ne tient pas dans la largeur demandée ; ses champs disent la borne et la largeur en bits : seules `value_u32()` et `value_usize()` la produisent, jamais `declare`). `BuildSettingRefusal`, avec `fault()` et `message()`. `BuildSettingMessage`, avec `as_str()` : écrit sur place, sans allocation, à la compilation comme à l'exécution. `BUILD_VARIABLE_PREFIX` (`"T3DD_"`, `Fixed (format)`). La macro exportée `build_setting!(clé, variable, défaut, borne basse, borne haute)` : la clé et la variable sont des textes écrits tels quels, la lecture se fait dans une constante interne à la macro. `write_unsigned_decimal` devient `const` et panique avant d'écrire si la place manque. `DECIMAL_BASE` (`u8`) est publique (`Fixed (math)`) : les crates qui en écrivaient une copie (`t3dd_tasks`, `t3dd_scene`) lisent celle-ci, à leur lot de levée. Lot : `levee-base` | §4 |
| 29 | (même conformité, précision du point 8) dans `noise.rs`, les quatre nombres des quartiles (`quantile(sorted, 1, 4)`, `(1, 2)`, `(3, 4)` de `median_and_range`) sont `Fixed (math)` : les quarts qui définissent un quartile, pas des réglages ; seuls les deux facteurs de la règle du bruit (`task.noise.iqrs`, `task.noise.clock_steps`) en sont. Lot : `levee-tasks` | §4 |
| 30 | (`ecs.md` amendement 24 point 30) **`DOTTED_NAME_MIN_SEGMENTS` et `is_dotted_name` sont publiques** et réexportées à la racine de `t3dd_base` : la règle « un nom du moteur a au moins deux segments » s'écrit une seule fois, et `t3dd_reflect` (les noms stables) la lit au lieu de la recopier. Exception de fichiers : `crates/t3dd_base/src/label.rs` et `src/lib.rs`, à `levee-reflect`, pour ces deux visibilités et rien d'autre | §4 |
| 31 | (arrêt de l'auteur de `levee-journal-collections-profiling`, 2026-11-27 ; précision du point 7) **`profiling.zone_text_max_bytes` se lit par l'aide du socle**, comme tout réglage de build (points 27 et 28 : une seule forme), et non par un `option_env!` écrit à part : `t3dd_profiling` dépend donc de `t3dd_base` (même couche, aucun cycle : `t3dd_base` ne dépend que de `quanta`). Exception de fichier : `crates/t3dd_profiling/Cargo.toml`, pour cette dépendance, son inscription dans `public-deps` si l'interface la montre, et la phrase de l'option `instrumentation`, qui dit « the Tracy client is not built » au lieu de « no third-party code is built ». Éteint, le profileur ne coûte toujours rien à l'exécution : le test `zero_cost` passe sans changement. Lot : `levee-journal-collections-profiling` | §9 |
| 32 | (même arrêt ; `MAX_RECORD_WORDS` était à la fois la limite d'un contrat public et une réserve sur la pile, que `reglages.md` amendement 19 point 32 ne laisse pas en dur ; l'amendement 10 point 7 notait déjà la mise à zéro d'un tampon de 32 mots à chaque écriture et à chaque lecture) **un enregistrement fixe porte son tampon** : `FixedRecord` gagne le tampon de ses mots (un type associé, un tableau de `WORDS` mots, avec sa valeur vide) ; l'écrivain et chaque lecteur d'un anneau à séquence ne réservent et ne mettent à zéro sur leur pile que les mots de leur type (16 pour le journal au lieu de 32) ; `MAX_RECORD_WORDS` et son assertion disparaissent, et le point 10 ne la compte plus parmi les constantes `Fixed` ; un type de plus de 32 mots est admis. Le format de l'anneau ne change pas ; aucun `unsafe`, aucune allocation (les tests « zéro allocation » passent sans changement). Exception de fichiers : les blocs `impl FixedRecord` de `crates/t3dd_command/src/events.rs` et `src/record.rs`, pour le tampon et rien d'autre ; `levee-command` refusionne `develop` après la fusion de ce lot. Lot : `levee-journal-collections-profiling` | §3.5, §4 |
| 33 | (second arrêt de l'auteur ; **corrige le point 31**, qui affirmait à tort que `zero_cost` passerait sans changement) la seule ligne `t3dd_base` dans le manifeste de `t3dd_profiling`, sans aucun code qui s'en serve, fait échouer la preuve « l'option `sink-platform`, compilée à vide, laisse l'exécutable identique à l'octet » : mêmes instructions, mais un autre ordre des fonctions dans le module fusionné du profil `release`. On ne touche pas à cette preuve : **`t3dd_base` est une dépendance facultative de `t3dd_profiling`, amenée par l'option `instrumentation`** (`instrumentation = ["dep:tracy-client", "dep:t3dd_base"]`), la seule configuration où le texte d'une zone est coupé. Éteint, le profileur ne construit toujours aucun code tiers ni aucune autre crate du moteur : la phrase du manifeste reste vraie telle qu'elle est, et `zero_cost` passe sans changement. Le défaut et les bornes de `profiling.zone_text_max_bytes` sont des constantes toujours présentes (`Setting default`, `Setting bound`) ; le réglage lu par `build_setting!` et sa valeur compilée n'existent qu'avec `instrumentation` ; une constante toujours présente dit à la façade la valeur compilée, ou qu'il n'y en a pas (`Option`, vide quand le profileur n'est pas construit : un module éteint ne juge pas ses réglages, DEC-101). Exception de fichier inchangée : `crates/t3dd_profiling/Cargo.toml`, pour cette dépendance facultative et rien d'autre. Lot : `levee-journal-collections-profiling` | §9 |
| 34 | (conformité courte de `levee-project`, 2026-11-27 : conforme ; précise les points 13 à 17) (a) **Six ensembles**, un par domaine (`reglages.md` amendement 19 point 45 (a)) : `BuildMarkSettings`, `PresenceSettings`, `CreateSettings`, `CargoSettings`, `RustcSettings`, `VcsSettings`, listés dans `t3dd_project::SETTING_SETS`, que l'outil inscrit ; `ProjectSettings`, structure ordinaire, réunit les trois premiers, et `Project::new` comme `NewProject::create` le reçoivent et le contrôlent (`ProjectSettings::check`) ; `RustTools` n'est pas un ensemble : `RustTools::from_settings(&CargoSettings, &RustcSettings)` le construit, et son `Default` vient des déclarations. (b) **L'édition d'un jeu neuf** (corrige le point 17, qui supposait à tort que `project.create` lit le manifeste du moteur) : elle est lue par `project.module.export_catalog` dans la sortie de `cargo metadata` qu'il lit déjà (l'édition résolue des crates que tout jeu nomme ; si elles diffèrent, l'export est refusé en nommant la crate et les deux éditions) ; le catalogue `t3dd.modules.v1` porte la clé `edition`, obligatoire, et, sur une crate qui offre l'option `descriptions`, la clé facultative `descriptions-option = true` ; un catalogue sans édition est refusé avec la marche à suivre (« export it again ») ; le format garde son nom, aucun catalogue n'ayant été livré avant ce changement. (c) **L'activation des textes** (point 16) s'écrit `<dépendance>/descriptions` pour une dépendance gardée dans toutes les sorties et `<dépendance>?/descriptions` pour une dépendance facultative (marque `test` ou `development`), pour que `t3dd-test` n'allume jamais un module que sa marque exclut ; la forme suit la marque à chaque `project.module.set` ; `<dépendance>` est la clé du manifeste du jeu (le nom donné en cas de renommage) ; `check_presence` compare les textes de la marque à ceux du graphe résolu et refuse un écart. **Un jeu créé avant que la façade offre l'option** (`core-L7`) reçoit l'activation au prochain `project.module.add`, `remove` ou `set` ; `project.module.check` la signale quand elle manque et `project.module.generate` l'écrit. (d) Les neuf réglages `project.*` sont `writer = author` et `group = none` : l'outil n'est jamais un jeu livré. (e) **La forme des motifs git** (`project.vcs.lfs_patterns`, `project.vcs.ignore_patterns`, comme `reglages.md` amendement 19 point 41 (a)) : chaque motif tient sur une ligne, sans caractère de contrôle, refusé à l'écriture du réglage ; il est recopié tel quel dans `.gitattributes` ou `.gitignore`, où un saut de ligne glissait des lignes de plus. (f) La borne basse de `project.presence.read_block_bytes` (deux fois `MAX_MARK_BYTES`) est une limite du format : la déclaration lit une constante `Fixed (format)` (`reglages.md` amendement 19 point 9), jamais le nombre ; `find_in_file` est interne à la crate (la taille de bloc n'entre que par `Project::new`, qui la contrôle) ; les lignes `READ_BLOCK_BYTES` et `LOCK_REOPEN_TRIES` sont sorties du tableau « Constantes gardées en dur » du §9. Lot : `levee-project` | §3.2, §3.6, §4, §9 |
| 35 | (conformité finale de `levee-alloc`, 2026-11-27 : conforme) **`Pool::set_limits` ne corrige plus en silence** : un pool à plat qui reçoit `grow_and_report` est refusé (`Result<(), PoolLimitsError>`, `memory.pool_layout_needs_refuse`), ses limites inchangées, comme `Pool::new` le refuse à la création (§6.2, REG-14) ; il forçait `refuse` sans le dire, ce qui ne se voyait que pour un propriétaire sans registre (le registre refuse déjà la combinaison, amendement 25 point 13). Le plafond gardé au moins égal aux blocs tenus et au plus à l'espace des handles reste la règle du §4, dite dans la documentation de la fonction. Hors d'une frame, à `settings_changed` : le `Result` ne coûte rien sur un chemin chaud. Les refus du surveillant de pression ont chacun leur test, des deux côtés de chaque borne des cinq réglages. Lot : `levee-alloc` | §4, §6.2, §9 |
| 36 | (conformité courte de `levee-journal-collections-profiling`, 2026-11-27 ; **corrige la table du point 2**) (a) **Les bornes du plancher et du plafond de la règle des anneaux du journal sont celles de `journal.rings_max_bytes`**, de 256 Kio à 4 Gio, lues des constantes `RINGS_MAX_BYTES_LOWEST` et `RINGS_MAX_BYTES_HIGHEST` de `t3dd_journal` : la règle ne sort ainsi jamais des bornes de ce qu'elle calcule (le plancher admettait 64 Kio, sous la borne basse : une mémoire permise de 128 Mio donnait 128 Kio ; le même défaut est corrigé pour l'ECS, `ecs.md` amendement 25 point 22). Les constantes propres au plancher et au plafond (`RINGS_DERIVED_*_LOWEST`, `*_HIGHEST`) disparaissent : aucune borne n'est écrite deux fois. Test : la règle reste dans ces bornes aux valeurs extrêmes de ses trois facteurs et de la mémoire permise. (b) Le point 26 (a) ne vaut que pour `t3dd_alloc` : les bornes de `journal.*` et de `name.*` restent des constantes `Setting bound` de leurs crates, que la déclaration de la façade lit (`reglages.md` amendement 19 point 7). (c) `FixedRecord::Words` n'exige que `Copy + AsMut<[u64]>` (précise le point 32 : la condition `AsRef` ne servait nulle part) ; la ligne du §4 suit. (d) La constante publique de la longueur du texte d'une zone est `ZONE_TEXT_MAX_BYTES_BUILT: Option<usize>`, vide sans le profileur (point 33) ; `ZONE_TEXT_MAX_BYTES` de `commandes.md` amendement 26 point 5 est interne au profileur construit. (e) `core-L7a` déclare les trois réglages de la règle et leur liste `reads`, avec, côté registre, un test où chaque valeur posée dans une source change ce que le registre calcule, et un test qui accorde la liste `reads` et les constantes (comme `ecs.md` amendement 25 point 25). Lot : `levee-journal-collections-profiling` pour (a) et (c) | §3.5, §4, §9 |
| 37 | (premier tour de relecture de `levee-journal-collections-profiling` ; **corrige la table du point 7**) **la borne haute de `profiling.zone_text_max_bytes` est 65 534** (`u16::MAX - 1`, écrit ainsi) : le client du profileur épinglé refuse un texte de zone de 65 535 octets exactement, par une assertion du C qui arrête le processus (lu dans la source du client embarquée par `tracy-client-sys` 0.30.1, à l'envoi du texte d'une zone : la taille « strictement sous » le maximum de 16 bits ; la couche Rust de `tracy-client` 0.19.0 ne contrôle rien avant) ; un build réglé à 65 535 puis un texte de cette longueur arrêtaient le jeu. Test : la borne haute compile et un texte de cette longueur est envoyé sans arrêt ; la valeur d'après arrête la compilation. Lot : `levee-journal-collections-profiling` | §9 |
| 38 | (premier tour de relecture complète de `levee-project`, 2026-11-27 ; précise le point 34) (a) **Une commande qui écrit le manifeste du jeu le remet en place quand la suite échoue** : `project.module.generate`, quand elle répare un jeu ancien, remet le manifeste et le fichier de verrou des dépendances comme `add`, `remove` et `set` le font, par la même boucle écrite une fois ; sans cela un catalogue périmé laissait un manifeste que l'outil de build refuse, et chaque commande suivante échouait jusqu'à une réparation à la main. (b) **Ce qui détecte un manque et ce qui le répare lisent les mêmes dépendances**, d'une seule source : celles d'une plateforme et une dépendance renommée de l'espace de travail comprises ; sinon le contrôle reste en refus et chaque génération réécrit le manifeste à l'identique. (c) **Un motif de fichiers lourds s'écrit sous la forme que le gestionnaire de versions lit** : un motif qui porte une espace, un guillemet ou une barre oblique inverse s'écrit entre guillemets, échappé ; un motif vide est refusé, comme un caractère de contrôle (point 34 (e)). (d) Un test prouve que la création d'un projet emploie `project.create.lock_reopen_tries` : la valeur du réglage change le nombre de réouvertures vues par le chemin de la création. Lot : `levee-project` | §3.10, §9 |
| 39 | (corrections du premier tour de `levee-project` ; précise le point 38) (a) **Une dépendance renommée de l'espace de travail** : les commandes d'édition (`create`, `add`, `remove`, `set`) ne lisent pas le manifeste de l'espace de travail pour trouver son vrai paquet ; `generate`, qu'elles appellent toutes, la complète depuis la liste que rend l'outil de build : une seule source, et pas de lecture de plus. (b) **Un motif de fichiers lourds que le gestionnaire de versions lirait autrement que comme un motif** (il commence par la marque d'un commentaire, par celle d'un motif inversé ou par celle d'une macro d'attributs) s'écrit sous la forme citée du point 38 (c) si le gestionnaire le lit alors comme un motif ; sinon il est refusé, avec un message qui dit pourquoi. Aucun motif écrit ne peut donc devenir autre chose qu'un motif. Lot : `levee-project` | §3.10 |
| 40 | (second tour de relecture de `levee-project` : propre ; **corrige le point 38 (c)**) **un motif de fichiers lourds n'est cité que là où le gestionnaire de versions en a besoin** : quand il porte une espace, ou qu'il commence par un guillemet double ou par la marque d'un commentaire. Un motif qui porte seulement une barre oblique inverse ou un guillemet ailleurs s'écrit tel quel, comme avant : le point 38 (c) le citait aussi, et dans un projet déjà fait, avec un tel motif réglé à la main, la génération ajoutait une seconde ligne de même sens. Test : un tel motif, déjà dans le fichier, n'est pas doublé. Lot : `levee-project` | §3.10 |
| 41 | (conformité finale et troisième tour de relecture de `levee-project`, 2026-11-27 ; complète les points 34 (e), 39 (b) et 40) **Un chemin ignoré que le gestionnaire de versions lirait autrement est refusé** (`project.vcs.ignore_patterns`, le fichier d'exclusion du projet) : le point 34 (e) le recopiait tel quel ; or git lit un `#` en tête comme un commentaire, retire une espace de fin qui n'est pas échappée, et ne fait rien d'un motif vide : le chemin ignoré ne serait pas celui que l'auteur a écrit, sans que rien le dise. La génération refuse ces trois formes, par le refus des motifs, et son message dit comment l'écrire (une barre oblique inverse devant le `#` ou devant l'espace) ; une espace de fin n'est tenue pour échappée que si un nombre impair de barres obliques inverses la précède, comme git les lit par paires. Un projet d'aujourd'hui qui porte un tel chemin est refusé à la génération alors qu'il passait : avant, git ignorait autre chose que ce qui était écrit. La raison donnée dans le message est celle du fichier d'exclusion, pas celle du fichier d'attributs. Lot : `levee-project` | §3.2 |
| 42 | (retour de l'auteur de `levee-restes`, 2026-11-27) **(a) La profondeur de pile d'appels prise à l'ouverture d'une zone est un réglage de build** : `profiling.zone_call_stack_depth` (table ci-dessous), lu une fois à la compilation par l'aide du socle, comme `profiling.zone_text_max_bytes` (points 7, 27, 28 et 31 : une seule forme), avec sa constante `Setting default` et ses deux constantes `Setting bound` ; la constante `NO_CALL_STACK` de `sink_tracy.rs` disparaît. Un réglage de build et non un réglage lu en marche : la valeur est pliée par le compilateur, **rien n'est lu à l'ouverture d'une zone** (le chemin le plus chaud du profileur), et le défaut 0 donne le code d'aujourd'hui à l'octet près. La borne haute est la plus grande profondeur que garde le client du profileur épinglé : l'auteur la lit dans la source du client embarquée, cite l'endroit dans la phrase de la constante, et écrit dans la documentation du réglage ce qu'une valeur non nulle demande pour montrer quelque chose (les options du client que cette crate laisse coupées, dont `callstack-inlines`). **(b) Le nombre de coordonnées d'une position du monde, dans le schéma publié des commandes, se lit de `t3dd_math`** (`AXES`), et de là seulement (les maths viennent du socle, à un seul endroit) : `t3dd_command` prend `t3dd_math` en dépendance normale (elle n'était que de test ; même socle, aucun cycle, déjà compilée par la réflexion) ; pas de constante locale tenue égale par un test. Lot : `levee-restes` | `crates/t3dd_profiling/src/lib.rs`, `src/sink_tracy.rs` ; `crates/t3dd_command/Cargo.toml`, `src/schema.rs` |
| 43 | (conformité finale de `levee-restes`, 2026-11-27 ; **précise** les points 28 et 42) **l'aide des réglages de build rend aussi une valeur sur 16 bits** : `BuildSetting::value_u16()`, `const`, à côté des lectures qui existent ; elle juge la largeur sur la **borne haute déclarée** (une borne qui ne tient pas sur 16 bits arrête la compilation, avec un message qui nomme le réglage), jamais sur la valeur reçue. `profiling.zone_call_stack_depth` la lit, sans assertion ni conversion écrite dans la crate du profileur : une seule forme pour tout réglage de build (point 28). La borne de ce réglage est **0 à 62** : la plus grande profondeur que garde le client du profileur sur tout système (lue dans sa source). Lot : `levee-restes`, exception `crates/t3dd_base/src/build_setting.rs` (cette fonction et son test) | §4, §9 |

Réglages ajoutés au §9 (tous `machine = none` : des facteurs de règles, pas des traits de la machine) :

| Réglage | Type | Défaut et origine | Bornes | Unité | Portée ; sources | Prise d'effet |
|---------|------|-------------------|--------|-------|------------------|---------------|
| `memory.arena.initial_pages` | entier | 4 (facteur de la règle de `memory.arena.initial_bytes`, §9) | 1 à 4 096 | pages | moteur, projet | à la création d'une arène |
| `memory.pool.default_block_pages` | entier | 4 (facteur de `memory.pool.default_block_bytes`) | 1 à 4 096 | pages | moteur, projet | à la création d'un pool |
| `memory.block.direct_min_pages` | entier | 128 (facteur de `memory.block.direct_min_bytes`) | 1 à 65 536 | pages | moteur, projet | au prochain tampon direct |
| `memory.block.direct_min_floor_bytes` | entier | 2 Mio (plancher de la même règle) | 4 Kio à 1 Gio | octets | moteur, projet | au prochain tampon direct |
| `memory.release.nudge_delay_margin_ms` | entier | 100 (marge de `memory.release.nudge_delay_ms`) | 0 à 60 000 | ms | moteur, projet | immédiat |
| `memory.pressure.available_warning_fraction` | réel | 1/8 (part de `memory.pressure.available_warning_bytes`) | 1/1 024 à 1/2 | part de la mémoire permise | moteur, projet, plateforme | à la lecture suivante de la pression |
| `memory.pressure.available_warning_cap_bytes` | entier | 1 000 Mio (plafond de la même règle) | 16 Mio à 64 Gio | octets | moteur, projet, plateforme | idem |
| `memory.pressure.available_critical_fraction` | réel | 1/20 | 1/4 096 à 1/2 ; refusée au-dessus de la part d'alerte (REG-6) | part | moteur, projet, plateforme | idem |
| `memory.pressure.available_critical_cap_bytes` | entier | 400 Mio | 4 Mio à 64 Gio ; refusé au-dessus du plafond d'alerte | octets | moteur, projet, plateforme | idem |
| `memory.unread_total_bytes` | entier | 2 Gio (amendement 8 point 5) | 64 Mio à 2⁴⁸ | octets | moteur, projet, plateforme, session | `reload(host)` : lu quand le fait `memory.total_bytes` manque |
| `journal.rings_memory_fraction` | réel | 1/1 024 (amendement 13 point 5) | 1/65 536 à 1/16 | part de la mémoire permise | moteur, projet | celle de `journal.rings_max_bytes` |
| `journal.rings_derived_floor_bytes` | entier | 1 Mio | 256 Kio à 4 Gio (point 36 : les bornes de `journal.rings_max_bytes`) | octets | moteur, projet | idem |
| `journal.rings_derived_cap_bytes` | entier | 256 Mio | 256 Kio à 4 Gio (point 36) ; refusé sous le plancher | octets | moteur, projet | idem |
| `profiling.zone_text_max_bytes` | entier, build | 1 024 (`commandes.md` amendement 26 point 5) | 1 à 65 534 (point 37 : le protocole du profileur compte en 16 bits, et son client refuse exactement 65 535) | octets | projet | build (`T3DD_PROFILING_ZONE_TEXT_MAX_BYTES`) |
| `profiling.zone_call_stack_depth` | entier, build | 0 (aucune pile : la prendre coûte bien plus que la zone ; point 42) | 0 à 62 : la plus grande profondeur que garde le client du profileur sur tout système (lue dans sa source, points 42 et 43) | étages | projet | build (`T3DD_PROFILING_ZONE_CALL_STACK_DEPTH`) |
| `project.build_mark.max_variants` | entier | 64 (amendement 14 point 3) | 1 à 4 096 | variantes | projet, session | à la marque suivante |
| `project.cargo.program` | chemin | `cargo`, trouvé par le chemin de recherche (amendement 14 point 7) | — | — | utilisateur, session | immédiat |
| `project.rustc.program` | chemin | `rustc`, idem | — | — | utilisateur, session | immédiat |
| `project.presence.read_block_bytes` | entier | 1 Mio (amendement 17 point 5) | 128 Kio (deux marques au moins, les blocs se chevauchant d'une marque) à 64 Mio | octets | utilisateur, session | au prochain `project.module.check_presence` |
| `project.create.lock_reopen_tries` | entier | 8 (amendement 23 point 1) | 1 à 64 | essais | utilisateur, session | à la prochaine création |

**Amendement 25 (2026-11-26, validé par DEC-233 et DEC-237)** : la façade est coupée en deux lots. `L7a` construit le registre de réglages, l'applique au socle et à l'ordonnanceur et le sert par MCP depuis un hôte sans fenêtre ; `L7b` garde le reste. Le mainteneur, questionnaire du 2026-11-26 : « Avancer la façade ». Le statut et le bloc « Validation » ne changent pas. **Retouches de la conformité du contrat versées le 2026-11-29 : points 88 à 114**, avec `ordonnanceur.md` amendement 30 points 5 à 10, `reglages.md` amendement 22 point 6 et `gpu.md` amendement 8 lignes 43 et 44 ; le bloc des signatures est celui du point 107. **Conformité de l'hôte (points 68 à 84) : non conforme, point 115.** **Retouches de la conformité de l'hôte versées le 2026-11-29 : points 116 à 130**, avec `frame.md` amendement 20 points 186 à 188, `commandes.md` amendement 42 point 3 et `ordonnanceur.md` amendement 30 point 12. **Dernières retouches versées le 2026-11-29 : points 131 à 155** (les secondes relectures du contrat et de l'hôte, deux besoins du module des entrées) ; **le bloc des signatures est celui du point 155**. **Points 156 à 167 versés le 2026-11-29** (la relecture des points 131 à 155 : conforme après retouches, aucun bloquant, trois majeurs, dix mineurs, qu'ils lèvent). **Points 168 et 169 versés le 2026-11-29** (la relecture des points 156 à 167 : conforme après une retouche, la signature du point 157). **Points 170 à 177 versés le 2026-11-29** (les arrêts de l'auteur du contrat ; le design suit le code pour les signatures qui diffèrent du bloc du point 155 ; l'hôte offre aussi des valeurs). **Points 178 à 186 versés le 2026-11-29** (ce que la conformité courte du contrat codé demande : chaque fil vivant d'une vie surveillé à l'arrêt ; le nom d'une capacité vérifié au lancement ; aucun `impl Trait` dans une signature publique ; l'horloge au constructeur ; le numéro de vie jamais réemployé). **Points 187 à 206 versés le 2026-11-30** (le reste de l'hôte, `modules-garde`, l'émetteur, les ressources d'un module, le réveil du journal qui suit l'hôte, l'essai du repos de la boucle). **Points 207 à 219 versés le 2026-11-30** (les retouches de leur conformité : le réveil du journal qui ne se perd pas, le refus d'un second hôte avant tout effet, les signatures). **Points 220 à 233 versés le 2026-11-30** (ce que la conformité courte de l'hôte et les deux premières zones de sa relecture demandent : les signatures publiques de l'hôte au bloc du point 155 ; plus aucun verrou pendant une image ; un module éteint puis rallumé vite garde ses systèmes ; trois faux échecs levés ; la boucle se rendort quand un module attend un fournisseur bloqué ; ce que rendent `module.list`, `module.describe`, `module.status` et les événements `module.started` et `module.stopped` ; les essais qui changent de lot ; le lot neuf `horloge-comptee`). **Point 234 versé le 2026-11-30** (la conformité des points 207 à 233). **Point 235 versé le 2026-11-30** (les corrections de l'hôte au second tour de relecture de `core-L6` ; le dernier refus sous un mot de séquence). **Point 236 versé le 2026-11-30** (ce que dit la fin des corrections du second tour de `core-L6`). **Point 237 versé le 2026-11-30** (le troisième tour de relecture de `core-L6` : le texte d'un code de refus des graphes). **Point 238 versé le 2026-11-30** (le troisième tour de relecture de `core-L6` : ce que les corrections de l'hôte fixent). **Point 239 versé le 2026-11-30** (ce que la conformité des points 237 et 238 accorde en place). **Point 240 versé le 2026-11-30** (le premier tour de relecture d'`essai-repos-service`). **Point 241 versé le 2026-11-30** (le quatrième tour de relecture de `core-L6` : les lâchers à l'abri d'une panique, tout allumage échoué dit, deux commandes sur un allumage qui finit d'échouer). **Point 242 versé le 2026-11-30** (ce que la conformité du point 241 accorde en place). **Points 243 à 251 versés le 2026-11-30** : ce que le cinquième tour de relecture de `core-L6` fait trancher (chaque fin de préparation réveille l'hôte, celle d'un travail refusé comprise : la marque qui taisait ce réveil pouvait le faire manquer à une vraie issue, et le point 241 (f) est retiré ; un allumage redemandé puis annulé après une chute est dit annulé ; `module.enable` ne retient pas un module que l'hôte éteint ; l'allumage en attente pris avant tout ; à l'arrêt de l'hôte toute commande en attente reçoit sa réponse ; une panique rattrapée dans un lâcher se compte et se dit ; étude de l'architecte).

Ce que cela change pour le mainteneur : dès la fusion des lots de levée et de `L7a` (vague V15 de `docs/plan/P1-lots.md`, au lieu de V18 pour la façade entière), un agent ou une personne lance l'hôte `p1-settings-host` sur un projet, et par MCP liste, décrit, lit et écrit chaque réglage du moteur ; les fichiers de réglages du projet sont lus et contrôlés au lancement, une valeur hors bornes refusée avec sa plage. Les réglages du socle et de l'ordonnanceur prennent effet dans cet hôte ; ceux du monde et de la boucle d'images sont contrôlés et gardés, et prennent effet avec `frame-L3` et `L7b`.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **la coupe** : L7 devient `L7a` puis `L7b` (table des lots ci-dessous, qui remplace la ligne L7 du §14). `L7a` ne crée ni conducteur, ni piste de simulation, ni module, ni l'exemple `p1-simulation` ; `L7b` part de `L7a` fusionné et ne touche aucun de ses fichiers. Raison : le registre et son application n'attendent ni `frame-L3`, ni `core-L6`, ni `commandes-L3` ; seuls le conducteur, les modules et l'exemple les attendent | §3.7, §14 |
| 2 | **le démarrage de `L7a`**, étapes 1, 2, 4, 5 et 6 de §3.7 (« L'ordre de démarrage du moteur entier » ; les étapes 3, 7 et 8 sont à `L7b`) : (1) `MonotonicClock::start`, `ThreadStopwatch::calibrate`, `t3dd_journal::set_clock`, `install_hash_seed` ; les faits lus une fois (mémoire, topologie, les quatre dossiers de l'utilisateur, `clock.resolution_ns`, `host.caller_may_wait`, `device.class`, `power.*`), remplacés par `--fact` et `setting.facts_override` ; (2) le registre construit avec tous les ensembles du point 3 ; (3) les fichiers lus — `settings/project.toml`, `settings/platforms/*.toml`, `settings/profiles/*.toml` du dossier `engine.project_dir`, le fichier du joueur, `--settings-file` — puis la ligne de commande (`--set`, `--fact`, `--grant`) ; (4) le registre de réglages gelé, `SettingsCatalog` et `SettingsSearch` publiés par `RegistryBuilder::publish`, puis le registre de commandes gelé, `SettingsService` construit (registre, `profile_compiler()`, source d'appel de `setting.user.save`, droits `persist`), `UserFilePlace` publié, la version du jeu donnée au service ; (5) l'ordonnanceur créé (point 5) ; (6) les valeurs du socle appliquées (point 6) ; puis la boucle de service sans piste (point 7) et le serveur MCP de l'hôte (point 8). Un démarrage refusé (fichier illisible ou hors bornes sous `setting.strict_files`, clé déclarée deux fois, fait mal formé, `engine.project_dir` illisible) écrit l'erreur, son code et son conseil sur la sortie d'erreur et rend `ExitCode::FAILURE` : rien n'est servi | §3.7 |
| 3 | **les ensembles inscrits par `L7a`** ; il n'en déclare que deux. `EngineCoreSettings` et `CommandCoreSettings` sont déclarés ici, leurs défauts et leurs bornes nommés par les constantes `Setting default` et `Setting bound` des crates de couche 0 et de `t3dd_command` (amendement 24 points 1, 2, 4, 6, 12 et 18 ; `commandes.md` amendement 32 points 1, 2, 3 et 7). Sont inscrits tels que leurs crates les déclarent : les ensembles de `t3dd_settings` (`setting.*`, `declare_sets`), `TaskSettingSets` (`task.*`), `EcsSettings` (`ecs.*`, `levee-ecs-a`), `FrameConductorSettings` (`frame.*`, `levee-frame`) ; et ceux que le programme d'hôte passe pour les crates que la façade ne lie pas (`HostLaunch::sets`, point 9) : `McpSettings` (`mcp.*`) pour `p1-settings-host`. **Précise l'amendement 24 point 19** : l'ensemble d'un module (`scene.*`) entre par l'étape `declare` du module (`core-L6`, à `L7b` et `scene-L7`), jamais par la façade, qui ne dépend d'aucun module (DEC-101) ; l'ensemble d'une crate d'outil (`project.*`, `utcp.*`, et `mcp.*` dans le programme `t3dd`) est inscrit par l'outil (`commandes-L6`). Une clé inscrite deux fois fait échouer le démarrage en nommant les deux ensembles | §3.7, §9, §14 |
| 4 | deux réglages neufs, déclarés dans `EngineCoreSettings` (table ci-dessous) : `engine.project_dir`, le dossier du projet dont les fichiers sont lus ; `engine.service_only.lot_budget_us`, le budget d'un lot de la boucle de service sans piste. Aucun autre nombre : les attentes, les classes et les piles des fils, les capacités lisent des réglages existants (points 5 à 8) | §9 |
| 5 | **l'ordonnanceur à `L7a`** : créé après le gel avec le `SchedulerConfig` des valeurs résolues de `task.*` et des faits, et le fournisseur `NativeThreads` ; le registre des commandes dans un `Arc`, `set_runner(job_runner(Arc::downgrade(..)))`, `command_places` rempli par `job.max_running` avant le départ ; `SchedulerHandle` publié, `TASK_SET` inscrit ; `set_energy_state` au démarrage et à chaque changement des faits `power.*`, simulés compris ; `Scheduler::command_job_cancelled(JobId)` après `Registry::cancel_job` ; à chaque lot de la boucle de service : `ThrottleEvents::observe`, la pompe des sujets `task.*`, la demande `task.topology.reread`, le fournisseur du fait dérivé `cpu.throttled`, le fait `cpu.level_ratio`, la capacité des niveaux dans `cpu.levels` (`ordonnanceur.md` amendements 21 point 20, 24 point 10, 25). **`ordonnanceur.md` amendement 26 point 5 est à `L7a`** : la topologie est relue une fois, juste après le gel, si `task.topology.same_level_ratio` ou `task.throttle.calibration_runs` résolus diffèrent de leur défaut déclaré. **Le point 9 est à `L7b`** : un hôte sans piste n'a pas de période d'image ; `L7a` crée l'ordonnanceur sans `initial_frame_period` (période « inconnue » : aucune attente active, aucun lot de fond coupé), ce qui est juste pour un hôte qui dort entre deux commandes ; `L7b` la remplit de `frame.sim.rate_hz` résolu quand il attache le conducteur | §3.7 |
| 6 | **ce qui prend effet dans l'hôte de `L7a`** : au démarrage, puis après chaque passe qui change un ensemble (`SettingsService::take_changed_sets`), la façade passe les valeurs résolues : `apply_memory_settings`, `apply_journal_settings`, `apply_name_settings`, `Registry::apply_settings` (`CommandSettingsValues`), `Scheduler::apply` (les `task.*` immédiats, et `WorkerArena::set_policy` par lui, amendement 24 point 11) ; un réglage `reload(host)` est gardé en attente, dit par `setting.pending.list`, et vaut au lancement suivant. Les réglages de build (`math.deterministic`, `memory.allocator`, `reflect.descriptions`, `reflect.pattern.*`, `profiling.*`, `command.envelope.max_warnings`, `task.spin.clock_read_every`) se lisent par `setting.get` ; les écrire rend `setting.build_time`. **Ce qui est contrôlé et gardé jusqu'à son lecteur** : `frame.*` (le conducteur, `L7b` sur `frame-L3`), `ecs.*` (les mondes de simulation : `World::apply_rules` et `apply_step_facts` au lot de service, `frame-L3` et `L7b`), `command.play.*` et les réglages de portée `track` d'une piste de simulation (`frame-L3`), `engine.role` (`L7b`). Leur valeur est contrôlée (bornes, combinaisons, faits), versionnée, rendue par `setting.get` avec sa provenance, écrite dans les fichiers par les commandes de fichiers ; elle prend effet quand son lecteur naît, sans relancer : la version courante lui est remise à sa naissance | §3.7, §9 |
| 7 | **la boucle de service sans piste** (`ServiceOnlyLoop`), sur le fil de la façade : réveillée par le registre (`set_service_waker`), par une opération de stockage rendue, et à la prochaine échéance (`SettingsService::next_due`, l'intervalle de la pression `memory.pressure.poll_interval_ms` et son recul au repos, `memory.pressure.idle_poll_max_ms` et `memory.pressure.idle_backoff_factor`) ; endormie sinon, sans délai de relecture (D16 : zéro CPU au repos). Un lot : S1 (`begin_lot`, `apply_waiting`, `start_due_saves`) ; la frontière « commandes seules » de la piste principale (`apply_surface_writes` sur `MAIN_TRACK`, sans avancer de simulation, `commandes.md` §3.13) et les lectures du nœud 2 ; S2 (`apply_global_writes`, l'état prêté présentant `SettingsService` et `SchedulerHandle`) ; `close_pass`, `give_back_version`, les ensembles changés appliqués (point 6) ; `free_released`, `service_storage`. La piste principale y a un état de commandes sans entité (`ServiceOnlyWorld` : `BoundaryReads`, `PlayerTable`), pas un monde de l'ECS : un hôte sans simulation ne paie aucun stockage. `engine.service_only.lot_budget_us` est la fin du lot (`GlobalInput::deadline`) et la durée du « pas » que lisent `command.boundary_budget_permille` et `command.busy_retry_permille`. Ce code sert, après `L7b`, tout hôte lancé sans piste de simulation ; un hôte qui a un conducteur ne l'emploie pas, son lot de service est celui de `frame-L3` | §3.7, §5 |
| 8 | **le serveur MCP de l'hôte** (`commandes.md` amendement 33). La façade ne lie pas `t3dd_mcp` (une crate d'outil n'entre jamais dans un jeu, §3.6, et la façade est dans chaque jeu) : elle donne au programme d'hôte ce qu'il faut pour le brancher (`ServedBy` : le registre gelé dans son `Arc`, une source d'appel de l'origine `link`, auteur `agent`, aux portées de `mcp.grants`, `mcp.confirm_classes` et `--grant`, jamais `approve` ; des fils dédiés de rôle `Service`, par `Scheduler::spawn_dedicated`, classe `task.dedicated_class.link`, pile `task.stack_bytes.dedicated.link` ; les valeurs résolues des ensembles qu'il a passés) et elle s'arrête quand le serveur rend la main. **La sortie standard de l'hôte n'appartient qu'au serveur** (transport stdio de MCP : rien d'autre qu'un message valide n'y est écrit) : `t3dd_engine` et `p1-settings-host` refusent `clippy::print_stdout` au niveau de la crate (un refus de plus, jamais un `allow`), et le test `stdout_holds_only_mcp_messages` le vérifie | §3.7 |
| 9 | **le programme `p1-settings-host`** (`examples/p1-settings-host`, membre du workspace) : hôte `tool`, profil `headless`, jamais un jeu (il n'est pas dans `dev.crate_graph.game_workspaces`) ; `main` lance la façade avec ses ensembles (`mcp.*`), sert MCP sur son entrée et sa sortie standard par le plan B de `t3dd_mcp` sans l'option `rmcp`, et s'arrête quand l'entrée se ferme et que chaque requête lue a sa réponse. Lancement par un client MCP, en sous-processus : `p1-settings-host --project <dossier> [--set clé=valeur]… [--settings-file chemin] [--fact nom=valeur]… [--grant portées]`. Il reste après P1 : l'hôte sans fenêtre qui pilote les réglages d'un projet sans lancer de jeu (PIL-5). Page `docs/manual/settings-host.md` | §3.2, §3.7 |
| 10 | **l'arrêt à `L7a`** : le serveur MCP fermé et ses fils rendus, les appels en attente répondus (`commandes.md` amendement 33 point 5), les fichiers du joueur en attente écrits, `Scheduler::stop`, le registre lâché sur le fil de la façade (`registry_ends_on_facade_thread`). `L7b` insère avant `Scheduler::stop` la fermeture du conducteur (`close`, `frame.md` amendement 9 point 11) et l'arrêt des modules, dans l'ordre inverse du tri | §3.7 |
| 11 | **le partage des points 18 et 19 de l'amendement 24** : point 18 (réglages de build déclarés par la façade) en entier à `L7a`, avec l'option `descriptions` de la façade, qui allume celle de `t3dd_reflect` (point 16) ; pour les lire, `L7a` écrit les deux constantes qui manquent, `t3dd_math::DETERMINISTIC_BUILT` et `t3dd_reflect::DESCRIPTIONS_BUILT` (`cfg!(feature = …)`, une ligne chacune, comme `t3dd_alloc::MIMALLOC_V2_BUILT` et `t3dd_ecs::ROLLBACK_BUILT`). Point 19 : `L7a` déclare les deux ensembles de la façade et inscrit ceux du point 3 ; `L7b` n'inscrit aucun ensemble lui-même : les modules inscrivent les leurs par `declare`, l'outil les siens | §9, §14 |
| 12 | (`ecs.md` amendement 25 point 14) **la pile d'un thread et la place d'un motif** : la façade déclare le réglage de build `reflect.pattern.stack_room_bytes` avec les trois autres (point 11), et une combinaison invalide, contrôlée au gel (REG-6) : la pile d'un thread qui vérifie une valeur réfléchie (une commande, la lecture d'un document, l'écriture d'un réglage : `task.stack_bytes.*`, `link.thread_stack_bytes`) ne peut pas être plus petite que la borne basse de son propre réglage plus cette place ; le refus nomme les deux réglages. Raison : la borne basse d'une pile dit ce que le thread prend pour lui, la place d'un motif s'y ajoute, et un débordement de pile ne se rattrape pas. Lot : `L7a` | §3.7, §9 |
| 13 | (conformité de `levee-alloc`) **ce que la façade contrôle à la place de `t3dd_alloc`**, au gel (REG-6), chaque refus nommant les deux réglages : `memory.pressure.idle_poll_max_ms` au moins égal à `memory.pressure.poll_interval_ms` ; la part et le plafond critiques au plus égaux à ceux d'alerte ; `memory.pool.max_bytes` au moins égal aux blocs de départ du pool. **Une mémoire permise sous la borne basse de `memory.budget_bytes`** (64 Mio) : le moteur ne démarre pas, et le refus du gel nomme le fait et la borne (l'intervalle « 64 Mio à la mémoire permise » est vide : aucune valeur n'est choisie à la place). **L'ordre des faits de mémoire** : ils sont lus à l'étape 1 avec le défaut de `memory.unread_total_bytes` ; si la mémoire physique était illisible et que la valeur résolue diffère du défaut, la façade relit les faits de mémoire une fois après le gel, avant de créer l'ordonnanceur. **Deux codes de refus** : le registre refuse d'abord (`setting.out_of_range`) ; `memory.setting_out_of_range`, le refus des constructeurs de `t3dd_alloc` (qui ne voit pas le registre), ne se rencontre que dans du code sans registre. Lot : `L7a` | §3.7, §9 |
| 14 | (`frame.md` amendement 12 point 59) `core-L7a` écrit, à côté de `CommandCoreSettings`, la fonction du lecteur de frontière (`command.boundary_budget_permille`, `command.busy_retry_permille`, `command.play.*`, avec les règles `auto`) et ses tests ; `core-L7b` la remet au conducteur avec les deux déclarations quand il le crée. Lots : `core-L7a`, `core-L7b` | §3.7, §14 |
| 15 | (`ecs.md` amendement 27 point 9, `frame.md` amendement 12 point 71) **la mesure au démarrage des coûts de la propagation du placement** : `core-L7b` la pose en tâche sur les workers de frame, une fois par processus et à chaque `task.topology.changed`, la garde, et la remet au conducteur pour ses mondes ; jamais dans un pas. Test : `propagation_costs_measured_once_per_topology`. Lot : `core-L7b` | §3.7, §14 |
| 16 | (conformité courte de `core-L7a`, 2026-11-27 : « conforme après retouches », huit écarts majeurs) **(a) L'ordre du démarrage, tel qu'il est juste** (précise les points 2 et 6) : gel des réglages ; catalogue et recherche ; **les valeurs de la couche 0 (mémoire, journal, noms) avant l'ordonnanceur**, pour que les arènes naissent avec la bonne politique ; l'ordonnanceur ; le registre de commandes construit (le `SchedulerHandle`, la place du fichier du joueur et l'état de l'hôte publiés) puis gelé ; `SettingsService` ; les valeurs des commandes et l'énergie. `boot_order_holds` garde cet ordre réel par une marque posée à chaque étape, et compte les lectures des faits (topologie, énergie, mémoire), pas une marque. **(b) Rien d'autre que le service dans un lot de la boucle sans piste** : le vidage du journal et la relecture de la topologie et de l'énergie sont des tâches de la bande `Service`, hors du lot (§13, inchangé : le lot les y poste) ; la façade pose le réveil armé du journal (`set_idle_waker`) au démarrage, une fois. Aucune écriture de fichier sur le chemin d'un lot. **(c) Un réglage dit « au lot suivant » suit une écriture en marche** (REG-7, REG-14) : à chaque ensemble changé, la boucle relit `engine.service_only.*`, le budget de frontière et les bornes de la piste principale, et réarme l'échéance de la pression ; seuls les ensembles qui nourrissent l'ordonnanceur lui repassent sa configuration. Test `service_only_settings_follow_a_write` (écrit par `setting.set`, lu au lot suivant). **(d) Tout fichier passe par l'interface de stockage** (`reglages.md` §3.20) : le fichier de `setting.facts_override` et le contrôle du dossier du projet se lisent par `StorageCalls` ; le moteur de stockage est choisi une fois et passé au lecteur et au registre de commandes ; aucun `std::fs` dans la façade. L'étape `web-target` analyse `t3dd_engine` (à `core-LT6`). **(e) Les commandes globales passent par `Registry::open_global`** (`commandes.md` amendement 34) : la table d'attente ne grandit jamais au-delà de sa réservation, les identités prennent leur tranche de la source de session. **(f) Trois réglages que le §9 dit « à clé » sont déclarés sans clé jusqu'à `core-L7b`** : `memory.pool.layout` et `memory.pool.max_bytes` (les pools naissent avec les modules), `memory.budget.class_cap_bytes` (un défaut par classe demande `reglages-defaut-par-cle`) ; `core-L7b` pose les clés. **(g) La combinaison « pile d'un fil et place d'un motif »** (point 12) est refusée à l'écriture, pas seulement au démarrage. **(h) Précisions de forme** : `ServedBy` tel que le lot l'a écrit (`agent_source` reçoit les portées de `mcp.*`, que la façade ne lit pas elle-même ; `follow` et `count_server`, que `commandes.md` amendement 33 demande ; `resolved` rend une référence, sans allocation ; `serve_and_report`) ; l'intervalle de lecture de la pression s'allonge quand aucun appel n'a été appliqué ni aucun ensemble changé depuis la lecture d'avant (point 7) ; `engine.service_only.lot_budget_us` suit le pas d'un jeu neuf (DEC-116) par une constante écrite une fois tant que `frame.sim.rate_hz` n'est pas déclaré, puis lit le défaut que publie le lot qui le déclare ; `device.class` sans lecture possible vaut `desktop`, dit au journal (la lecture de la batterie vient avec `core-L7b`) ; l'identité d'un projet est le nom de son dossier jusqu'à `core-L7b`, qui lit celle de son manifeste : limite dite au manuel ; au point 5, la topologie n'est relue que pour `task.topology.same_level_ratio`, jamais pour `task.throttle.calibration_runs`. **(i) Ce qui revient à d'autres lots** : le réveil au dépôt d'une commande, `BackgroundRunner::cancelled` et `PlayLimits::from_values` : `commandes-reveil` (`commandes.md` amendement 35), fusionné avant ce lot, qui les appelle à sa reprise de `develop` ; la marque des workers de frame dans `cpu.levels` et la version du jeu donnée à `SettingsService` : `core-L7b`. **(j) Le démarrage est trop long** : environ 450 ms observés (pas d'un banc), dont 210 ms d'étalonnage du chronomètre, pour un budget de 20 ms (Q-7) : la condition du §12 est remplie, l'étalonnage sort du chemin de démarrage (une tâche de service ; le chronomètre lit l'horloge du système jusqu'à sa fin) : lot `demarrage-etalonnage`, à ouvrir, confirmé par `bench/demarrage` | §3, §4, §9, §13, points 2, 5, 6, 7, 12 et 14 |
| 17 | (conformité courte de `commandes-reveil`, 2026-11-27 ; **corrige** les points 5 et 14, comme le point 16 (i) le disait déjà) **la façade n'appelle pas `Scheduler::command_job_cancelled`** : le registre prévient le lanceur (`BackgroundRunner::cancelled`, `commandes.md` amendement 35 point 2), qui rend la place ; la méthode publique est retirée (`commandes.md` amendement 37 point 7 (f)). **Le lecteur de frontière appelle `PlayLimits::from_values`** avec les valeurs de `command.play.*` (une structure à champs nommés) et la cadence : les règles `auto` ne vivent que là. **Le réveil que la façade pose** (`set_service_waker`) suit le contrat de `commandes.md` amendement 37 point 7 (b) : le registre regroupe déjà les réveils, la boucle sans piste n'a qu'à ne jamais en perdre un. Lot : `core-L7a` (second temps, après la fusion de `commandes-reveil`) | §3.7 |
| 18 | (premier temps de la conformité courte de `core-L7a`, 2026-11-27 : ses deux arrêts et ce qu'il a trouvé hors de ses fichiers) **(a) Le dossier du projet absent est refusé** : la façade demande `StorageCalls::root_exists` pour la racine du projet (`commandes.md` amendement 37 point 8) avant toute lecture ; absent, le démarrage s'arrête avec une erreur qui nomme le dossier ; le contrôle par la liste de `settings/` disparaît. **(b) La combinaison « pile d'un fil et place d'un motif »** (points 12 et 16 (g)) est refusée à l'écriture par les ensembles de piles eux-mêmes (`ordonnanceur.md` amendement 27 point 2) ; la façade ne garde aucun contrôle qui fasse double emploi. **(c) Les workers de service de l'hôte sans fenêtre** prennent la classe `economy` (`ordonnanceur.md` amendement 27 point 1 : la règle lit `host.kind`, que la façade pose) ; le test du démarrage le lit dans `task.status`. **(d) La lecture de la pression sous macOS alloue** (cinq allocations par lecture, dans `t3dd_alloc`) : au lot `alloc-pression-apple` ; d'ici là, le test sans allocation de la boucle prouve que la boucle n'ajoute rien à cette lecture, et le dit. **(e) Admis** : `set_journal_file` prend un verrou du journal au seul lot où `journal.file` change (une écriture de réglage, jamais une image) ; les commits du premier temps suivent des groupes de fichiers. Lot : `core-L7a` (exceptions de fichiers : sa ligne du plan) | §3.7, §9 |
| 19 | (premier tour de la relecture complète de `core-L7a`, zone de la boucle, 2026-11-28 ; **précise** les points 10, 12 et 16) **(a) Le registre de commandes est lâché à l'arrêt.** Le registre gardait l'état de l'hôte, qui gardait les compteurs confiés par le serveur, qui gardaient le registre : une boucle de possession ; le dossier des points de reprise, verrouillé au gel, restait sur le disque à chaque lancement. L'état de l'hôte ne garde qu'une référence faible vers ces compteurs ; ce qui réveille la boucle ne garde que son compteur de réveils, jamais l'état entier. Le rapport d'arrêt dit `registry_ended_here = true` dans un arrêt ordinaire. Test : `a_counted_server_leaves_nothing_at_the_stop` (un hôte dont le serveur se fait compter : le registre lâché ici, plus aucun dossier ni verrou laissé). **(b) L'ordre de l'arrêt est celui du point 10** : le serveur fermé et l'arrêt de ses fils demandé, **puis** les fichiers du joueur ; le rapport ne compte comme laissé qu'un fil encore en vie après la fin de l'arrêt, jamais un fil qui finit pendant qu'on le compte. **(c) Un refus dit sa vraie cause** : un fil du serveur qui ne peut pas partir rend le refus de l'ordonnanceur, « unwound » ne s'écrit qu'après une panique ; un fichier à la place du dossier du projet se dit « pas un dossier », jamais « absent ». **(d) Les piles** : `ordonnanceur.md` amendement 27 point 9 (a) (le défaut suit la place d'un motif) ; la sorte d'hôte dans la configuration de l'ordonnanceur : son point 9 (b). **(e) Après une relecture de la topologie**, les faits neufs sont poussés avant que la configuration de l'ordonnanceur soit bâtie : la classe des workers de service est juste dès ce lot. **(f)** Le repli de la cadence la plus lente se calcule de la borne haute du budget d'un lot (une source), ou part si la plage garantit qu'il n'est jamais pris ; `sleeps` ne compte un sommeil que si la boucle a dormi. Lot : `L7a` | §3.7, §3.9, §9 |
| 20 | (premier tour de la relecture complète de `core-L7a`, zones du démarrage, des réglages et des tests, 2026-11-28 ; **précise** les points 2, 11, 13, 16 et le §9) **(a) Les chemins de la session** : un chemin relatif qui commence par `./` est celui du dossier de travail, admis ; un chemin absolu se compare au dossier de travail une fois les deux rendus absolus et normalisés par leur texte (aucune lecture du disque) ; le refus nomme le dossier auquel il compare. **(b) Le fichier du joueur** : le dossier du projet est rendu absolu au démarrage, par son texte (`--project .` vaut le dossier de travail) ; un fichier à sa place se dit « pas un dossier » ; un `setting.dev_user_dir` vide ne donne aucune place (le repli part) ; **la place se calcule une fois les fichiers du projet et de la session lus**, pour que `setting.dev_user_dir` et `setting.user_file` prennent effet comme ils sont déclarés ; un hôte de développement sans place le dit au journal. **(c) Un fait donné que le moteur refuse arrête le démarrage** (point 2) : un `cpu.levels` que la topologie refuse rend `engine.fact_invalid` avec la raison, jamais deux sources qui se contredisent. **(d) La pression mémoire** : le contrôle d'ensemble de `memory.pressure.*` compare aussi, sur les valeurs résolues, le seuil critique au seuil d'alerte, en octets (le §9 le borne déjà ainsi) : le registre refuse à l'écriture tout ce que le surveillant refuserait, par une seule fonction que les deux appellent ; un refus du surveillant, s'il arrive encore, s'écrit au journal, jamais jeté. **(e) Les bornes « à la mémoire permise »** (`memory.pressure.available_warning_bytes`, `memory.budget_bytes`, `memory.budget.class_cap_bytes`, et `history.max_total_bytes` de `commandes.md` §9.4) suivent la mémoire permise : un contrôle d'ensemble compare la valeur résolue à celle que tient une règle lisant le fait ; s'il faut pour cela une borne de registre qui lit un fait, c'est un amendement de `reglages.md`, et le lot s'arrête sur ce point. **(f) Admis** : un nombre de pages écrit dont la taille dérivée sort de sa borne est ramené à la borne, et la description du réglage le dit ; `name.max_bytes` prend effet tout de suite, aux noms suivants (le §9 disait au prochain lancement) ; `memory.huge_pages` prend effet par plateforme si le registre sait le dire, sinon le lot s'arrête sur ce point. **(g) Le réglage de build `profiling.zone_call_stack_depth`** rejoint les réglages de build du profilage (`core.md` amendement 24 points 42 et 43). **(h) Une seule source** : les noms des faits vivent à côté du catalogue des faits (`KNOWN_FACTS`, dans `t3dd_settings`), que la façade lit ; la comparaison des réglages des commandes changés est écrite dans `t3dd_command`, par une déstructuration complète (un champ oublié ne compile pas) ; la borne des synonymes est une constante calculée de `t3dd_command` ; `t3dd_frame` et `t3dd_tasks` publient chacun la liste de leurs ensembles, que la façade lit au lieu de la recopier ou de reconnaître un préfixe ; la règle des poids de recherche s'appelle, elle ne se recopie pas. **(i) Rien de refait pour rien** à un changement de réglage ni au démarrage : seuls les ensembles qui nourrissent une valeur sont relus, les valeurs déjà tenues se passent ; les niveaux des canaux du journal ne se réappliquent que s'ils changent. **(j) Les tests ne laissent rien chez l'utilisateur** : chaque test donne ses trois dossiers (configuration, données, cache) sous le dossier du test ; aucun dossier n'est créé dans les vrais dossiers de la personne qui lance les tests ; chaque défaut moyen de ce tour a son test par le vrai programme ; deux hôtes ne vivent jamais ensemble dans un test. **(k) Le manuel** dit vrai sur chacun de ces points, et l'index des exemples nomme l'exemple. Exceptions de fichiers, ces seules lignes : dans `t3dd_settings`, les noms des faits à côté de `KNOWN_FACTS` ; dans `t3dd_command`, la comparaison des réglages changés et la borne des synonymes ; dans `t3dd_frame` et `t3dd_tasks`, la liste publiée de leurs ensembles ; `examples/README.md`. Lot : `L7a` | §3.7, §9, §12 |
| 21 | (premier tour de la relecture complète de `core-L7a`, la zone des tests, 2026-11-28 ; **précise** les points 10 et 20) **(a) L'arrêt n'attend pas sans fin les fichiers du joueur** : l'attente des écritures en cours (point 10) est bornée par un réglage neuf, `engine.stop.user_files_budget_ms` (entier, défaut 5 000, plage 0 à 600 000, pris à l'arrêt, portée `host` ; `to_measure` ; le défaut est l'ordre de grandeur du délai qu'un système laisse à un programme pour finir avant de le dire bloqué, choisi par l'agent qui conduit) ; le délai passé (un stockage figé : un dossier réseau, un disque qui ne répond plus), l'arrêt continue : chaque fichier non écrit est compté (`user_files_failed`) et nommé au journal ; l'ancien fichier reste entier (l'écriture est atomique) ; l'attente dort jusqu'à la fin d'une écriture ou jusqu'à l'échéance, sans réveil périodique. **(b) Le fichier du journal que l'hôte a ouvert** (`journal.file`) **est fermé à la fin de son arrêt**, après son dernier enregistrement : rien d'ouvert ne reste après un hôte, et un dossier d'essai s'efface sous toute plateforme. **(c) Les aides des tests de la façade vivent en une seule source** : `crates/t3dd_engine/tests/common/mod.rs` (l'attente d'un fait, le dossier d'essai qui s'efface et ses trois dossiers, la borne des regards) ; le test du programme (un autre paquet) attend la fin du programme, dans la borne, avant de le tuer : chaque test voit un arrêt qui bloque. Exception de fichiers : `crates/t3dd_engine/tests/common/**`. Lot : `L7a` | §3.7, §9, §12 |
| 22 | (corrections du premier tour de `core-L7a`, 2026-11-29 : six arrêts de l'auteur ; **précise** le point 20 et `ordonnanceur.md` amendement 27 point 9 (b)) **(a) La classe de service d'un hôte suit sa sorte** : la configuration de l'ordonnanceur porte la sorte d'hôte (`host_kind`, `None` par défaut), et son repli de `service_class` appelle `service_class_of_host` ; ces seules lignes de `crates/t3dd_tasks/src/participant/scheduler.rs` et de la configuration sont au lot, avec le test `the_default_config_takes_the_rule_of_its_host`. **(b) Une seule fonction juge les seuils de pression** (point 20 (d)) : `t3dd_alloc` rend publique la fonction qui juge les valeurs de pression ; son surveillant et le contrôle d'ensemble de la façade l'appellent, et la comparaison récrite dans la façade est retirée (ces seules lignes de `t3dd_alloc` sont au lot). **(c) Les bornes « à la mémoire permise »** (point 20 (e)) attendent une borne de registre qui lit un fait : un lot à part, `reglages-borne-fait`, dont le point de design reste à écrire dans `reglages.md` (la forme de la déclaration ; quand la borne est jugée ; ce que devient une valeur quand le fait change) ; d'ici là les quatre réglages gardent leur borne d'aujourd'hui, l'application au socle ramène ou refuse comme aujourd'hui, et la description de chacun le dit. **(d) `memory.huge_pages`** garde `reload(host)` sur tous les systèmes : le registre ne dit pas une prise d'effet par système, et relancer l'hôte est juste partout ; le §9 le dit. **(e) Un fichier du joueur illisible est mis de côté dès le démarrage** : `t3dd_settings` rend publique la fonction qui écrit la date du jour dans le nom du fichier mis de côté (une source), et la façade l'appelle (ces seules lignes de `t3dd_settings` sont au lot). **(f) Le test de la règle du budget d'un lot** attend la déclaration de `frame.sim.rate_hz` : il va à `core-L7b`. **(g) Les doublons qui restent se retirent** : les noms des drapeaux de la ligne de commande se lisent de `t3dd_settings` (ses seules lignes d'export) ; le nombre de microsecondes par seconde se lit de `t3dd_base` (la constante qui y est, ou une ligne de plus) ; les aides en double des réglages du socle ; les faits écrits après le gel, sans effet, ne le sont plus. Laissé : une macro pour les neuf énumérations miroirs (préférence de style, aucun défaut). Lot : `L7a` | §3.7, §9, §12 |
| 23 | (2026-11-29 ; DEC-251, réponse 2 du mainteneur à `presentation.md`) **le module `vendor_latency` est pris par défaut pour l'hôte « jeu »** : sa ligne passe de la table des modules au choix à celle des modules pris par défaut ; un nouveau projet l'a actif ; il prend l'outil du fabricant quand le pilote l'offre, notre pilote de rythme sinon ; éteint, il ne coûte rien. Aucun lot de P1 n'en dépend : la ligne est lue par `basse-latence-L1` | §3.2 |
| 24 | (2026-11-29 ; demandé par `presentation.md` §13.6, validé par DEC-251) **la remise du fil principal** : quand le module `window` est présent dans l'hôte, la façade crée le conducteur sur un fil dédié (`spawn_dedicated`, puis attaché en rôle `Conductor`, classe `Critical`, `CoreOccupancy::Sleeping`) et donne le fil principal à `WindowPump::run` (`presentation.md` §4), qui le garde jusqu'à l'arrêt du moteur ; sous iOS et le Web, `WindowPump::run` ne rend jamais la main, et l'arrêt se fait dans son rappel de sortie. Sans `window`, rien ne change : le conducteur tourne sur le fil qui appelle `Engine::run` (`frame.md` amendement 13 point 114). Lot : `facade-fil-principal` (P2, après la porte de P1 : `core-L7b` ne peut pas nommer un type d'une crate de P2 qui n'existe pas encore) | §3.2, §3.5 |
| 25 | (2026-11-29 ; demandé par `presentation.md` §13.6) **un type commun dans `t3dd_base`** : `pub struct DisplayKey(pub u64);`, l'identité native d'un écran (l'identifiant que le système donne, comparé tel quel), partagée par `presentation.md` (`DisplayInfo`) et `gpu.md` (`GpuAdapterInfo::displays`) ; aucun sens hors de l'égalité. Créé par `gpu-L1`, le premier lot qui le lit, qui y passe son identifiant d'écran (une ligne) | §4 |
| 26 | (2026-11-29 ; demandé par `presentation.md` §13.6) **les noms des modules de la ligne « fenêtre, entrées, présentation »** : `window`, `input`, `present` ; `xr` reste au choix, éteint (DEC-182) | §3.2 |
| 27 | (2026-11-29 ; demandé par `gpu.md` §13.6 et `presentation.md` §13.6, avant `gpu-L8`) **la réouverture en cascade** : la commande `module.reopen` (classe `control` ; arguments `name`, `dry_run` ; jouable d'un terminal comme toute commande) éteint le module `name` et tous les modules allumés qui le requièrent, puis rallume **le même ensemble**, en une seule opération. Le module `gpu` la pose lui-même depuis son fil de veille quand sa politique d'appareil perdu est `reopen` (`gpu.md` §3.21) ; elle est appliquée à la frontière de commandes. **Le fil** : ses arrêts et ses allumages tournent au nœud S3 du lot de service, sur les workers de frame, comme tout `stop` et tout `install` ; jamais sur le fil principal ni sur le fil de veille ; les `prepare` du rallumage tournent en tâches de fond, comme pour `module.enable`. **Sans attente** : chaque étape tient dans la part de S3 ; `present` rend la main sans attendre ses surfaces ; la seule attente permise reste celle de la fermeture de l'appareil, bornée par `gpu.device.close_wait_ms`, qui ne joue pas après une perte. **L'ordre** : les arrêts dans l'ordre inverse du tri (`present`, `vendor_latency` et `xr` avant `gpu`), puis les allumages dans l'ordre du tri (`gpu` d'abord) ; un module qui ne requiert pas `name` ne s'arrête pas (`window`, `input`) ; une étape qui atteint la part de S3 reprend au service suivant. **Les événements** : `module.stopped` et `module.started` par étape, comme aujourd'hui, puis `module.reopened {name, modules}` à la fin. **Les refus et les pannes** : `module.reopen_underway` si une réouverture du même module est déjà en cours (la seconde n'est pas empilée) ; un module dont le rallumage échoue reste éteint avec ceux qui le requièrent, les autres sont rallumés, et l'événement `module.reopen_failed {module, reason}` le dit ; rien n'est réessayé en boucle (la politique de `gpu.md` §3.21 décide d'une nouvelle tentative). Aucun coût quand aucune réouverture n'est en cours. Test de référence : `device_lost_reopens_modules` (`gpu-L8`). Lot : `modules-reouverture` (P2, après la porte de P1 et `core-L7b` ; avant `gpu-L8` et l'essai `device_loss_keeps_windows_and_recreates_surfaces` de `presentation-L2`) | §3.7, §9 |
| 28 | (second tour de la relecture complète de `core-L7a`, zone B, 2026-11-29 : aucun défaut grave, deux moyens, un faible ; **précise** les points 20 à 22) **(a) Le fichier du journal reçoit les derniers enregistrements de l'arrêt** (corrige le point 21 (b), mal tenu) : à l'arrêt, le journal est vidé d'abord, son fichier encore ouvert ; puis la fermeture est demandée et le journal vidé une seconde fois ; le compte rendu de chaque vidage est lu, et un vidage qui n'a pas pu se faire est dit sur la sortie d'erreur du programme, le seul endroit qui reste. Test : la ligne d'un fichier du joueur non écrit à l'arrêt se retrouve dans le fichier du journal. **(b) Un refus de l'ordonnanceur ne fait rien perdre** : l'application des réglages changés rend les valeurs de la mémoire déjà mises en force même quand l'ordonnanceur refuse sa configuration ; la boucle réarme alors la lecture de la pression ; une topologie relue en attente n'est pas jetée par ce refus : elle est redonnée à la passe suivante. Tests : un lot où `memory.pressure.poll_interval_ms` passe de 0 à une valeur et où l'ordonnanceur refuse la sienne lit la pression ensuite ; une topologie relue survit à un refus. **(c) Une topologie relue arrive à l'ordonnanceur avec la configuration des faits qu'elle a poussés, jamais avant** : tant que ces faits attendent `setting.fact_settle_ms` (un fait qui rend des moyens mûrit avant de s'appliquer, `reglages.md`), la topologie attend avec eux, sans faire tourner la boucle (l'échéance du fait la réveille déjà) ; un fait qui retire des moyens s'applique tout de suite, et la topologie avec lui. Écarté : donner la topologie tout de suite et la classe deux secondes plus tard (l'ordonnanceur verrait une machine et les règles d'une autre). Test : sur une relecture qui passe d'un niveau à deux, l'ordonnanceur ne reçoit jamais la topologie neuve avec la classe d'avant. **(d) Une seule source, encore** : les noms de faits recopiés dans `crates/t3dd_settings/src/file/command_line.rs` et `crates/t3dd_tasks/src/commands/settings.rs` se lisent de `fact_names` (ces seules lignes sont au lot) ; la configuration de l'ordonnanceur, bâtie deux fois, l'est par une seule aide de la façade ; `flag_value` de `t3dd_settings` est public (la façade lit la forme `--flag=value` d'une seule source). **(e) Retouches** : la cadence la plus lente d'un lot est une constante, sans conversion refaite à chaque appel ; les aides des piles de `t3dd_tasks` qui ne sortent pas de la crate redeviennent privées, et la phrase de la constante qui recopie un réglage de build dit ce qu'elle est ; le test de l'arrêt borné vérifie que l'écriture retenue est bien celle du fichier du joueur, et son stockage d'essai ne reste pas bloqué pour un autre test ; plus aucun numéro de point ou d'amendement dans les commentaires que le lot a écrits. Lot : `core-L7a` | §3.5, §3.7, §12 |
| 29 | (second tour de la relecture complète de `core-L7a`, zone A, 2026-11-29 : aucun défaut grave, un moyen, deux faibles ; **précise** les points 20 à 22) **(a) La place du fichier du joueur se calcule sur ce que le registre retiendra** : une seule fonction de `t3dd_settings` dit « la valeur écrite la plus forte d'un réglage avant le gel » ; elle ne lit que les couches que le réglage déclare dans ses sources (un `setting.dev_user_dir` écrit au fichier du projet, où il n'est pas admis, ne déplace rien) et range les fichiers de la session comme le registre (par chemin, le dernier gagne) ; la façade n'a plus de règle à elle. Tests : `dev_user_dir` écrit au fichier du projet ne déplace pas le fichier du joueur ; deux fichiers de la session donnés dans les deux ordres rendent la même place. **(b) Un fichier du joueur n'est mis de côté que s'il est refusé avec les limites réglées** : avant de le mettre de côté, il est relu avec la limite de taille que le projet règle ; s'il passe, il entre comme un fichier lu. **(c) `engine.project_dir` porte le chemin que le démarrage prend** : le chemin rendu absolu, poussé au même endroit qu'il est calculé. **(d) Une seule source, encore** : le refus des seuils de pression porte lui-même les noms des réglages en cause (une ligne de `crates/t3dd_alloc/src/pressure.rs`), que la façade ne recopie plus ; la copie des poids de la recherche est écrite une fois ; le dossier de travail vit dans un petit module commun, que le démarrage et les réglages lisent sans se tenir l'un l'autre. **(e) Retouches** : l'application des réglages ne reçoit les ensembles de la mémoire que s'ils ont changé (le repli que rien n'atteint part, avec le point 28 (b)) ; un jeu livré sans place pour le fichier du joueur le dit au journal, et la cause donnée nomme aussi un nom de projet qui n'est pas un texte valide ; le conseil d'un argument refusé liste de nouveau les arguments admis. Lot : `core-L7a` | §3.5, §12 |
| 30 | (second tour de la relecture complète de `core-L7a`, zone C, 2026-11-29 : aucun défaut grave, un moyen dans le manuel, deux faibles, quatre tests ; **précise** les points 20 à 22) **(a) Le manuel dit l'ordre des sources tel que le programme le tient** (`docs/manual/settings-host.md`) : dans la liste « la plus forte en dernier », le fichier du joueur vient avant les fichiers de la session et la ligne de commande, qui l'emportent sur lui ; la phrase sur `setting.dev_user_dir` dit qu'il n'est admis que de la session (point 29 (a)) ; le nom d'un fichier mis de côté dit aussi le compteur d'une seconde mise de côté du même jour. **(b) Les tests gardent ce que leur nom dit, sans dépendre de la charge** : `service_only_loop_sleeps_at_rest` attend que la boucle dorme et que le journal n'ait plus rien en attente avant chaque mesure, et vérifie « au plus un lot par sommeil » ; `pressure_thresholds_inverted_are_refused_at_the_write` fait mûrir le fait tout de suite (`setting.fact_settle_ms` à 0), vérifie que le fait est pris, puis ce que le registre en fait ; `memory_rules_follow_each_of_their_factors` prend un nombre de pages calculé sur la page lue, pour que chaque facteur change le résultat ; `the_file_of_the_journal_is_closed_at_the_stop` attend d'abord, dans le fichier, un enregistrement d'avant l'arrêt ; le test des seuils inversés dans un fichier cherche les noms des deux seuils dans le refus. **(c) Une seule source dans les tests** : le dossier des points de reprise et le chemin du fichier du joueur se lisent du réglage résolu ou d'une aide écrite une fois ; les retouches de style du rapport (une branche que rien n'atteint, un `drop` sans effet, un texte qui dit « empty » pour `null`, un chemin de type écrit en entier, plus aucun numéro de point dans les commentaires que le lot a écrits). Lot : `core-L7a` | §12 |
| 31 | (`ecs.md` amendement 31 point 36 : les motifs préparés à la compilation ; **retire** le point 12 et le point 16 (g), **précise** le point 11 et l'amendement 24 point 18) **la façade ne déclare plus qu'un réglage de build des motifs** : l'ensemble `reflect.pattern` garde `program_capacity`, dont `setting.get` rend la valeur compilée (`t3dd_reflect::PATTERN_PROGRAM_CAPACITY`) et dont la raison de prise d'effet devient « la dérivation compile chaque motif quand sa crate se compile » ; `kept_on_stack`, `stack_room_bytes` et `interval_capacity` sortent de l'ensemble, de la liste des réglages de build du test `build_settings_read_and_refused_on_write` et des constantes que la façade importe. **La pile d'un fil ne porte plus la place d'un motif** : la vérification d'un texte ne réserve plus rien sur la pile ; la combinaison « pile d'un fil et place d'un motif », contrôlée au gel et à chaque écriture, part avec le réglage qu'elle lisait, et le test `a_stack_under_its_bound_plus_the_pattern_room_is_refused_at_the_write` tombe. Aux valeurs par défaut, rien ne change pour une pile (`ordonnanceur.md`, même amendement). La ligne `reflect.pattern.*` du manuel de l'hôte (`docs/manual/settings-host.md`) reste vraie. Lot : `reflect-motifs-a-la-compilation`, exceptions de fichiers, après la fusion de `core-L7a` | §3.7, §9 |
| 32 | (troisième tour de la relecture complète de `core-L7a`, deux zones, 2026-11-29 : aucun défaut grave ni moyen, cinq faibles, un essai ; **précise** les points 28 à 30) **(a) Une topologie relue et refusée n'est pas redonnée dans le même lot** : quand l'ordonnanceur vient de la refuser avec les changements mis en force, la passe ne la lui redonne pas aussitôt ; elle attend la passe suivante (point 28 (b)) ; une cause, une configuration bâtie, un avertissement au journal. **(b) `engine.project_dir` n'est admis que de la ligne de commande** : le démarrage le lit avant tout fichier ; écrit dans un fichier de la session, il donnerait à `setting.get` un autre dossier que celui que l'hôte sert ; une telle ligne est refusée par son nom, comme toute source qu'un réglage n'admet pas, et le manuel le dit. **(c) Le conseil d'un argument refusé se bâtit des noms que le code déclare** : aucun nom d'argument recopié ; un essai garde que chaque argument de l'hôte y est. **(d) Le fichier du joueur est copié une fois au démarrage**, pas deux. **(e) Les essais** : `the_file_of_the_journal_is_closed_at_the_stop` attend la ligne dans le fichier, pas un vidage « pas occupé » (une ligne écrite dans le même tic d'une horloge grossière reste en attente d'un vidage) ; l'essai de la boucle qui écrit `task.frame_workers` vérifie que l'écriture a changé quelque chose et que l'ordonnanceur a le nombre demandé ; l'aide qui démarre un hôte d'essai prend elle-même la garde « un hôte à la fois » ; les essais de l'exemple lisent le nom de la couche de sa constante. **(f) Laissé au lot `essais-communs`** : le relais de stockage d'essai, écrit une troisième fois ici (les deux autres sont dans `t3dd_settings` et `t3dd_command`). Lot : `core-L7a` | §12 |
| 33 | (vu en rejouant les cibles mobiles pendant `levee-tooling`, vérifié sur `develop` le 2026-11-29 ; **précise** le §6.7) **le socle compile pour iOS** : `mimalloc` 0.1.52, la dernière version de la crate, ne compile pas son option `extended` pour `aarch64-apple-ios` (dans la lecture de ses statistiques, deux de ses crates ne s'accordent pas sur le signe d'un caractère du C ; macOS et Android ne sont pas touchés), si bien que rien de ce qui dépend de `t3dd_alloc` ne compile pour iOS et que l'étape `mobile-targets` de la CI tomberait. `t3dd_alloc` ne prend l'option `extended` que sur les cibles où elle compile ; ailleurs, ce qu'il en tire (la version de l'allocateur et ses statistiques en JSON, deux lectures hors de tout chemin chaud) est rendu « non disponible » par son nom, comme une capacité que la plateforme ne porte pas (DEC-142), et le manuel le dit ; rien ne change sous Windows, macOS, Linux et Android ; l'allocateur lui-même est le même partout. La condition porte sur le système de la cible, jamais sur la machine. L'écart est dit dans le manifeste, avec la version de la crate où le revérifier, et se retire quand elle compile l'option pour iOS. Essai : le socle compilé pour `aarch64-apple-ios` sans avertissement (la part iOS de l'étape `mobile-targets`, rejouée sur la machine). Lot : `alloc-option-par-cible` | §6.7 |
| 34 | (corrections du troisième tour de `core-L7a`, 2026-11-29 ; **remplace** le point 32 (c) et précise le point 29 (e)) **le refus d'un argument liste les arguments de l'hôte, pas son conseil** : un conseil est une phrase fixe, vérifiée à la compilation, dont chaque valeur affichée est aussi une marque du texte du message ; y mettre la liste l'écrirait deux fois. La liste, bâtie des noms que le code déclare, est dans le texte du refus ; le conseil dit de ne donner que les arguments listés ; un essai garde que chaque argument de l'hôte y figure. `t3dd_settings::file::FileLimits::of` devient publique : la seule conversion des limites d'un fichier, que la façade appelle avant le gel. Lot : `core-L7a` | §3.5, §12 |
| 35 | (conformité finale de `core-L7a`, 2026-11-29 : conforme après retouches, trois majeurs, cinq mineurs) **(a) La capacité de chaque niveau dans le fait `cpu.levels`** (point 5, par renvoi à `ordonnanceur.md` amendement 25 point 8) **est à `core-L7b`**, avec la marque des workers de frame : `t3dd_settings::CpuLevel` n'a pas encore de champ pour elle, et rien dans l'hôte sans piste ne la lit. **(b) Les ensembles `frame.idle`, `frame.reload` et `frame.family.quota_weight` s'inscrivent dans l'hôte sans piste à la fusion de `frame-L6a`**, par la liste complète des ensembles `frame.*` que `t3dd_frame` publie alors, lue par la façade à la place de celle du seul conducteur ; l'essai `every_declared_set_inscribed_once` lit cette liste complète. D'ici là le manuel de l'hôte ne promet pas « chaque réglage » : il dit lesquels il sert. **(c) La partie publique de `t3dd_engine`** s'écrit au design à la fusion de `core-L7b`, qui la complète. **(d)** Les descriptions de `command.play.max_per_second` et de `command.play.max_per_tick` disent que la première ne sert qu'à la règle `auto` et qu'une seconde donnée la remplace (`commandes.md` amendement 37 points 12 (e) et 15 (g)). Lots : `core-L7a` ((d), le manuel), `core-L7b` ((a), (c)), `frame-L6a` ((b)) | §3.5, §9, §14 |
| 36 | (retouches de la conformité finale de `core-L7a`, 2026-11-29 ; arrêt de l'auteur) **La façade lit la liste des ensembles `setting.*` au lieu de la recopier** : `t3dd_settings` publie cette liste (`SETTING_SETS`, `reglages.md` amendement 20 point 16), que la façade et l'essai `every_declared_set_inscribed_once` lisent, comme ils lisent `t3dd_tasks::TASK_SETS`. Exception de fichiers pour ce lot : `crates/t3dd_settings/src/commands/declared.rs` et `commands/mod.rs` (la liste et son export). Lot : `core-L7a` | §3.5, §14 |
| 37 | (arrêts de l'auteur de `core-L6`, 2026-11-29, neuf points A1 à A9 et A10 ; tranchés par un architecte) **Ce qui change dans le contrat des modules, en une fois, avant que `gpu-L1`, `entrees-L1` et `commandes-L3` ne l'emploient** : `prepare` prend `&mut PrepareContext` (point 38) ; `PresentModule` gagne `needs` et `initial_state` (point 41) ; `ModuleDeclarations` gagne `system` et `family`, `memory_account` peut échouer, `StartOutput` ne porte plus de systèmes (points 40, 45) ; `check_load_fingerprint` prend le nom du module (point 39) ; `CoreSettingsSink` naît (point 46) ; `EngineRole` quitte le bloc `t3dd_module` (point 51). Le reste du §4 tient. Ces signatures ne changent plus sans amendement nommé | §4 |
| 38 | (A3, **corrige** le §4 et le tableau des étapes du §3.7, ligne `prepare`) **Ce que reçoit une préparation.** Une préparation tourne en travail de fond, qui survit à tout emprunt du fil qui la poste : elle ne peut tenir ni `&SettingsRegistry` (le registre gelé voyage, possédé, dans le service de réglages, de lot en lot) ni `&Scheduler` (possédé par la façade). Elle reçoit donc, **déplacé une fois** au moment où elle est postée, `PrepareInputs` : le registre des commandes gelé (`Arc<Registry>`, la forme publiée qui existe déjà), une copie des faits (`FactSet`), une copie de chacun des ensembles de réglages du module (valeurs résolues communes, `Box<dyn SettingSetValue>`), et un `TaskOpener` (`ordonnanceur.md` amendement 28 point 1). `PrepareContext` en donne la lecture (`module`, `commands`, `facts`, `settings(set)`, `tasks()` pour l'annulation, la cession et le progrès) et **ouvre lui-même** ce qu'un module garde au-delà de sa préparation : `open_lane(LaneSpec) -> Result<Lane, TaskError>`, `spawn_dedicated(DedicatedSpec, body) -> Result<DedicatedThread, TaskError>`, `spawn_fixed(kind, payload, band)`, `arm_timer(TimerSpec) -> Result<TimerHandle, TaskError>` ; ce qui est ouvert par là est inscrit au registre de l'arrêt du module (point 47). D'où `&mut PrepareContext` : l'inscription est une écriture locale au travail, sans `RefCell` ni verrou. `install` n'ouvre rien de cela (il tourne au nœud S3, sur les workers de frame, où ouvrir une voie allouerait) : le §3.7 le disait déjà. **Coût** : à chaque allumage seulement, la boîte du travail, la copie des faits, une copie par ensemble du module et un clone d'`Arc` ; rien sur un pas, rien sur un lot de service | §3.7, §4 |
| 39 | (A4, validé) `check_load_fingerprint(module: ModuleName, expected: &LoadFingerprint, found: &LoadFingerprint) -> Result<(), EngineError>` : le code `module.fingerprint_mismatch {module, field}` du §9 nomme le module, que l'empreinte seule ne porte pas | §4, §9 |
| 40 | (A5, validé) **`ModuleDeclarations::memory_account(&mut self, name) -> Result<MemoryAccount, EngineError>`** : la table des étiquettes de l'allocateur peut être pleine (`memory.accounts_full`) ; `declare` rend déjà un `Result`, le module propage. La pureté de `declare` tient : la déclaration d'une étiquette est idempotente par nom (`t3dd_alloc::declare_account` rend l'étiquette déjà déclarée sous ce nom), deux appels rendent la même. **`ModuleDeclarations::family(&mut self, family: SystemFamily)`** : la famille d'un module, avec sa cadence et son défaut de budget (`KeyDefault`, `frame.md` amendement 13 point 75), se déclare à `declare` | §3.7, §4 |
| 41 | (A2, première partie) **Les besoins et l'état au lancement voyagent comme `requires` et `hosts` : du manifeste à la liste générée.** `PresentModule` gagne `needs: &'static [&'static str]` (les faits sans lesquels le module est bloqué, §3.2) et `initial_state: InitialState`, avec `pub struct InitialState { pub development: bool, pub shipped: bool }` (vrai : allumé) et `InitialState::for_profile(self, HostProfile) -> bool` (`Headless` prend la valeur de développement, `reglages.md` amendement 11 point 4). `t3dd_project` lit `initial-state` dans le catalogue (clé **exigée** de tout module : un manifeste sans elle est refusé avec le code de clé manquante que le catalogue emploie déjà ; le seul module du dépôt, `t3dd_scene`, la porte) et la liste générée écrit les deux champs. Ni l'un ni l'autre n'entre dans l'empreinte `api_catalog` : ils ne changent pas l'interface du code, et un changement d'état au lancement ne doit pas refuser un rechargement. Écarté : déclarer `needs` et l'état au lancement dans `declare` (une seconde source, illisible des outils sans compiler, et `crate-graph` contrôle déjà `needs` dans le manifeste). Lot : `core-L6`, exception sur `crates/t3dd_project/src/catalog.rs`, `src/generate.rs` et leurs essais | §3.6, §4 |
| 42 | (A2, seconde partie) **`module.*.initial_state` est déclaré par `t3dd_module`** (ensemble `ModuleStateSettings`, `#[setting(name = "module.*.initial_state", keys = "modules")]`, choix `on` ou `off`, sources, portée et prise d'effet `reload(host)` du §9 inchangées). Le défaut de la déclaration est `on`, origine `reasoning:` (chaque module présent donne le défaut de sa clé ; `on` est l'état d'un module que le projet a pris) ; le défaut de chaque clé vient du manifeste par `ModuleHost::initial_state_keys(&self, profile: HostProfile) -> Vec<DeclaredKey>` (une clé par module présent, `KeyDefault { value, module, text }` avec le texte d'origine `manifest: initial-state`, `reglages.md` amendement 21 point 3), comme `family_budget_keys`. La façade (`core-L7b`) inscrit l'ensemble et ses clés avant le gel et passe à `prepare_all` l'état lu dans les valeurs résolues (la signature `initially_on: &dyn Fn(ModuleName) -> bool` reste) ; `link` y prend `on` en développement et `off` dans un jeu livré par son manifeste, sans cas à part. Écarté : déclarer le réglage dans `ModuleSettings` de la façade (fichier de `core-L7a`, que `core-L7b` ne touche pas, point 1). Lot : `core-L6` | §3.7, §9 |
| 43 | (A2, ce qui attend) **`needs` lu par l'hôte, l'état `Blocked`, sa relecture quand un fait change, les sujets `module.blocked` et `module.unblocked`, l'essai `blocked_module_says_why`** passent au lot neuf `core-L6b`, qui ne bloque aucun lot de la première fenêtre : la machine de mesure a une carte graphique et des entrées, et un module dont un fait manque échoue à sa préparation, en le disant, jusque-là. Coût voulu : au lot de service de la piste principale, une comparaison de la version des faits ; la relecture des besoins seulement quand elle a changé ; rien sur un pas | §3.2, §3.6, §14 |
| 44 | (A1) **Les nœuds des modules dans le lot de service.** `t3dd_module` fournit le nœud S3 (`ModuleServiceNode`) et la part des modules de S5 (`ModuleTrimNode`) ; `ModuleHost::compile_track_graphs` **les ajoute lui-même** au gabarit qu'il reçoit (`frame.md` amendement 16 point 142), le nœud S3 à la place « avant le vidage », le vidage des modules à la place « après le vidage », si bien qu'aucun graphe compilé pour des modules ne peut les oublier, à la naissance d'une piste comme à une recompilation. **En P1, seulement dans le graphe de service de la piste principale** (`ServiceTemplate::is_main()`), **et seulement si au moins un module est présent** : l'hôte n'est prêté qu'aux lots de la piste principale (`ServiceSource::take` de la façade), une autre piste ne paie donc aucun nœud. Ordre du graphe de la piste principale : S1, S2, crochet, S3, vidage de la frame (S5), vidage des modules, S6, chacun après le précédent. Pourquoi S3 après le crochet : un module allumé au même lot qu'un échange de code s'installe avec le code neuf. **Coût d'un lot sans travail de module** : un appel, une conversion de type (`downcast`), une lecture atomique relâchée (`ModuleBoard::pending`), le test d'une liste vide d'ensembles changés ; ni horloge, ni allocation, ni verrou ; un lot de service n'est lancé que si quelque chose attend (`ServiceDemand`). Lot : `core-L6`, par exception sur deux fichiers de `t3dd_frame` (`frame.md` amendement 16 point 142), **après la fusion de `frame-L3b`** et la reprise de `develop` (le lot part déjà de sa branche) | §3.7, §14 |
| 45 | (A1, la règle « S3 attend ses graphes ») **Les systèmes d'un module se déclarent à `declare`** (`ModuleDeclarations::system`) et non plus à `install` : une déclaration de système est une donnée statique, et les graphes du nouveau jeu de modules doivent être compilés **avant** que S3 n'installe (§3.7, `frame.md` §3.8) ; tant qu'ils n'étaient connus qu'après `install`, un module allumé n'entrait dans aucun graphe. Un module qui a plusieurs variantes déclare tous ses systèmes et garde inactifs ceux qu'il n'emploie pas. **La génération du jeu de modules** : l'hôte tient un compteur, augmenté à chaque demande acceptée qui change le jeu voulu (allumage, extinction, échec qui éteint des dépendants) ; `step_systems()` et `families()` rendent ceux du **jeu voulu** (modules allumés et non demandés éteints, plus ceux demandés allumés) ; `compile_track_graphs` marque les graphes de cette génération (`CompiledTrackGraphs::module_generation`, `frame.md` amendement 16 point 143) ; `ModuleHost::graphs_wanted(&self) -> Option<u64>` dit à la façade (une lecture atomique) qu'une génération attend ses graphes, qu'elle compile en travail de fond pendant que les préparations tournent. **S3 n'arrête ni n'installe** que si le lot porte des graphes de la génération courante ; sinon il laisse tout `pending`, et S6 lie ces graphes au même lot. Un nœud d'un module pas encore installé, ou arrêté, a son `ModulePresence` à « absent » : plan nul. Au démarrage, la façade compile les graphes de la génération 1 après `prepare_all`, et le premier lot les porte avec `install_all`. Essais : `module_change_waits_for_graphs` (sans graphes de la génération, rien ne bouge ; avec, le module est installé au même lot), `stopped_module_node_plans_nothing` (après l'arrêt par S3, le drapeau de présence de chaque nœud du module, celui que la recette donne au nœud et que le `NodeSpec` du graphe compilé partage (un `ModulePresence` cloné partage son état), lit « absent » ; essai unitaire de `host/board.rs` (point 236 (b)) ; l'exécution d'un nœud absent est déjà prouvée par `ordonnanceur.md`). Lot : `core-L6` ; ce qui demande la compilation à la bonne lecture : `core-L7b` | §3.7, §4 |
| 46 | (vu en jugeant A1 et A9 ; **précise** le point 6 et la ligne `L7b`) **Un seul preneur des ensembles changés par lot.** `SettingsService::take_changed_sets` vide ce qu'il rend : deux preneurs dans un même lot (S3 pour les modules, l'application du socle de la façade) se voleraient les ensembles. Dans un hôte qui a des pistes, **S3 est le seul preneur** ; il passe d'abord les ensembles changés au socle, puis aux modules (le socle démarre avant les modules, §3.7). Le socle les reçoit par `pub trait CoreSettingsSink: Send { fn sets_changed(&mut self, sets: &[usize], registry: &SettingsRegistry); }` (bloc du point 155, point 220), posé par la façade une fois (`ModuleHost::set_core_settings(&mut self, sink: Box<dyn CoreSettingsSink>)`) ; la façade y branche l'application de `core-L7a` (`core-L7b`). La boucle de service sans piste de `core-L7a` reste le preneur là où il n'y a pas de piste. **Les modules sont prévenus par rang** : une table rang d'ensemble vers module, faite une fois au gel, sans parcours de tous les ensembles ni de tous les modules à chaque lot (`reglages.md` amendement 21 point 4). S3 appelle aussi `SettingsRegistry::set_module_on` à chaque allumage et chaque extinction, si le registre lui est prêté en écriture ; sinon l'auteur le dit. **Coût** : au repos, le test de la liste vide ; quand des ensembles ont changé, un appel au socle et un appel par module concerné | §3.7, §4 |
| 47 | (A6) **Ce que le registre de l'arrêt d'un module porte en P1** : les systèmes et les ressources (fait) ; les **minuteries** et les **fils dédiés** ouverts par `PrepareContext` (point 38) : à l'arrêt, une minuterie encore armée est désarmée par l'hôte, un fil dédié pas encore fini reçoit `request_stop` (jamais d'attente au nœud S3) ; chacun est compté dans `module.stop_left_over {kind, count}`. Les **voies** se ferment en tombant (`Lane` se ferme à sa destruction) : rien à inscrire. **Nœuds de graphe, abonnements aux événements, services** : le contrat n'a en P1 aucune façon pour un module d'en inscrire ; règle : aucune voie d'inscription n'entre dans `t3dd_module` sans sa sorte au registre et sa vérification à l'arrêt. Essai : `module_restart_leaves_nothing` gagne une minuterie oubliée et un fil laissé en marche. Lot : `core-L6` | §3.16 point 5 |
| 48 | (A7) **La réponse de `module.enable` et `module.disable`.** Forme voulue, inchangée : la réponse finale vient quand `install` ou `stop` est fini ; au-delà de l'attente demandée, `pending` (`commandes.md` amendement 39 point 2). **En attendant `core-L6b`** : la réponse est rendue à l'acceptation, `Applied::Done`, avec les modules dans l'ordre où ils changeront et l'état de chacun (`starting` ou `stopping`) ; le manuel dit que la fin se lit par `module.started` ou `module.stopped`, qui portent l'invocation. Écart temporaire, levé par `core-L6b` après `commandes-L15`. Aucun lot de la fenêtre n'allume un module par commande : la façade les démarre au lancement | §3.7, §9 |
| 49 | (A8) **La portée `admin` d'un module comme `link`** se vérifie à la porte, étape 4 (`commandes.md` §3.5.1, `commandes.md` amendement 39 point 1) : l'annuaire porte le drapeau (`KnownModule::switch_needs_admin`, t3dd_base, écrit par la liste générée depuis le catalogue, qui le lit déjà). **En attendant `commandes-L15`** : `module.enable` et `module.disable` d'un module qui le déclare sont **refusés** (`command.permission_denied`, le message dit que la portée `admin` est exigée et que la vérification arrive) : refuser est sûr, laisser passer ne l'est pas. `link` s'allume au lancement par son état initial, `--link` ou son réglage : rien de la fenêtre ne passe par ces commandes | §3.6, §9 |
| 50 | (A9 ; **retire** la ligne `core-L6` du §14 « copies publiées insérées au `start` d'un module et retirées à son `stop` ») **Les copies publiées des ensembles d'un module sont dans chaque monde dès sa naissance, module allumé ou non** : c'est déjà ce que fait le registre (`track_born` puis `World::install_settings`, toutes les copies) et ce que le §3.7 demande (« ce qui est déclaré existe et se lit même quand le module est éteint »). `install` ne fait que lire ce qui est déjà là ; `settings_changed` à l'installation, tous les champs marqués, lui donne les valeurs. Écarté : insérer et retirer une copie par ensemble (une interface de plus dans `ecs.md`, une allocation par monde et par ensemble à chaque allumage, et une version déjà datée dans la file d'une piste qui trouverait sa copie retirée). Coût gardé : la place des copies d'un module éteint, une par ensemble et par monde, quelques centaines d'octets ; aucun coût de pas | §3.7, §14 |
| 51 | (A10) **`EngineRole` est le type de la façade** (`core-L7a` l'a écrit sous le nom `RoleChoice`, pour `engine.role`) : la ligne `EngineRole` du bloc `t3dd_module` du §4 passe au bloc `t3dd_engine`, sous le nom écrit ; un seul type | §4 |
| 52 | (**précise** `frame.md` amendement 13 point 92 (f)) l'essai `a_module_switched_on_wakes_a_sleeping_track` demande le conducteur, la façade et le lot de service avec S3 : il passe à `core-L7b` | §14 |
| 53 | **Les lots.** `core-L6` finit ce qu'emploient les lots de la fenêtre et la façade : points 38 à 42, 44 à 47, 50, et les écarts temporaires des points 48 et 49. Le lot neuf **`core-L6b`** prend le point 43 et la fin du point 48 ; `commandes-L15` prend `commandes.md` amendement 39 points 1, 2 et la fin du point 49. Ni `core-L6b` ni `commandes-L15` ne précèdent un lot de la fenêtre ; tous deux précèdent la porte de P1 | §14 |
| 54 | (demandé par `ordonnanceur.md` amendement 29 point 10, 2026-11-29) **Un module inscrit sa tâche d'amorçage à sa préparation** : `PrepareContext::enlist_priming(&mut self, kind: &'static PrimingKind, payload: TaskPayload) -> Result<Priming, TaskError>` (le nom du module rempli par le contexte), qui délègue à `TaskOpener::enlist_priming(&self, spec: PrimingSpec) -> Result<Priming, TaskError>` (`crates/t3dd_tasks/src/opener.rs`, exception). Le module garde le `Priming` dans son module préparé puis dans son état de marche ; **rien au registre de l'arrêt** : l'inscription tombe avec le module, comme une voie. Essai `a_priming_enlisted_at_prepare_falls_with_its_module`. Lot neuf **`modules-amorcage`**, après `core-L6` et `tasks-amorcage` ; `gpu-L3` l'attend | §4, §14 |
| 55 | (conformité des points 37 à 53, 2026-11-29 : **non conforme**, quatre bloquants, treize majeurs, douze mineurs) **Les points 37 à 53 sont repris par un architecte ; seul ce que la reprise confirme se code.** Les bloquants : (1) « S3 n'installe que si le lot porte les graphes de la génération courante » (point 45), codé à la lettre, empêche d'allumer un module en marche (les graphes arrivent d'ordinaire avant la fin de la préparation, puis plus aucun lot ne les porte) ; (2) « nœuds seulement si un module est présent » (point 44) laisse sans preneur les ensembles changés d'un hôte qui a des pistes et aucun module (contre le point 46) ; (3) la règle de l'arrêt des fils dédiés (point 47) ne se code pas avec ce que l'ordonnanceur donne, et compterait un faux reste à chaque arrêt ; (4) rien dans le contrat ne permet à un module de publier un fait ni d'apprendre qu'un fait a changé. **Aucun lot ne part du contrat avant la reprise** : `gpu-L1` et `entrees-L1` n'écrivent d'ici là que ce qui n'emploie pas `t3dd_module` | §3.7, §4, §14 |
| 56 | (reprise des points 37 à 53 après leur conformité, étape A ; **remplace** le point 37 et **précise** le point 55) **Le contrat des modules est celui du bloc du point 67**, en une fois : ce qu'un module a en main pour déclarer, préparer, ouvrir hors de la frame, publier et lire des faits, s'installer, être prévenu, se vider et s'arrêter. `gpu-L1`, `entrees-L1` et `commandes-L3` écrivent contre lui. Il ne change plus sans amendement nommé. Le point 55 est levé pour le contrat ; pour l'hôte et la façade, il est levé par les points 68 à 84 | §4 |
| 57 | (M4, M5 ; **remplace** le point 38 pour ce qui ouvre, et la phrase « `install` n'ouvre rien de cela ») **`ModuleOpener` : ce qu'un module ouvre, quand et d'où.** `PrepareContext::opener(&self) -> &ModuleOpener` ; le module clone la poignée (`Clone + Send + Sync`) et la garde dans sa valeur préparée, puis dans son état de marche, ou sur ses propres fils. Elle tient un `TaskOpener` et le nom du module, et offre, chacune déléguant à `TaskOpener` (`ordonnanceur.md` amendement 30 point 1) : `open_lane(LaneSpec) -> Result<Lane, TaskError>` ; `spawn_dedicated(DedicatedSpec, Box<dyn FnOnce(&DedicatedContext) + Send>) -> Result<DedicatedThread, TaskError>` (le fil est marqué au nom du module) ; `arm_timer(TimerSpec) -> Result<TimerHandle, TaskError>` (`TimerSpec::module` est remplacé par le nom du module) ; `retime_timer(TimerHandle, NanoDuration) -> bool` ; `disarm_timer(TimerHandle) -> bool` ; `spawn_fixed(&'static TaskKind, TaskPayload, Band) -> Result<(), TaskError>` ; `enlist_priming(&'static PrimingKind, TaskPayload) -> Result<Priming, TaskError>` (**précise** le point 54 : l'inscription passe par la poignée, au nom du module ; la ligne de `PrepareContext` du point 54 devient `ctx.opener().enlist_priming(…)`). **D'où** : partout **hors d'un pas** ; dans un nœud d'un graphe de pas, `TaskOpener` refuse avec `task.open_in_step` (`ordonnanceur.md` amendement 30 point 1). Une préparation, `install`, `settings_changed`, `facts_changed`, `stop` (le nœud S3 tourne entre deux pas) et les fils du module le peuvent : un fil par fenêtre ou par sortie quand une surface naît, le fil de manette quand une manette arrive, une minuterie dont la période suit un réglage. **Ce qui ne s'y trouve pas** : un `TaskContext` complet. `PrepareContext` ne rend que `is_cancelled()`, `should_yield()`, `publish_progress(ratio, stage)` et `scratch()`, qui délèguent au contexte de la tâche de préparation. `tasks()` est retiré (il donnait `arm_timer`, `spawn_child` et `wake_service_at` hors de toute marque). **Ce qui n'est pas suivi à l'arrêt** : une voie, qui se ferme en tombant avec la valeur qui la tient ; une tâche fixe, qui tourne une fois et finit (sa fonction ne suppose jamais son module en marche) ; une inscription d'amorçage (point 54). **Coût** : une ouverture coûte ce que coûte l'appel de l'ordonnanceur, plus l'écriture du nom ; rien sur un pas. Essais : `opener_kept_after_prepare_opens_a_thread_later`, `opener_refuses_inside_a_step`, `prepare_context_gives_no_task_context` (un essai de compilation refusée, écrit comme les refus de la crate) | §3.7, §4 |
| 58 | (B3 ; **remplace** le point 47, sauf sa règle « aucune voie d'inscription sans sa sorte au registre et sa vérification à l'arrêt », qui tient) **Le registre de l'arrêt des minuteries et des fils, ce sont les tables de l'ordonnanceur.** Rien n'est inscrit dans `t3dd_module` : chaque minuterie et chaque fil ouverts par `ModuleOpener` portent le nom du module dans la table de l'ordonnanceur. **À l'arrêt** : après le retour de `stop`, l'hôte appelle `TaskOpener::close_owned(module, &mut OwnedReport)` (`ordonnanceur.md` amendement 30 point 1). Effets : chaque minuterie encore armée du module est désarmée et comptée ; chaque fil vivant du module **qu'on n'a pas prié de s'arrêter** est prié par l'hôte et compté ; un fil **déjà prié** (par le module dans son `stop`, ce qui est la règle) **n'est pas compté**, et sa garde (`ThreadWatch`) passe dans la liste d'attente de l'hôte. Ce qui est compté sort dans `module.stop_left_over {kind, count}`, avec les sortes `timer` et `thread_not_asked`. **La liste d'attente** : à chaque lot de la piste principale où elle n'est pas vide, l'hôte relit chaque garde ; un fil fini en sort sans rien dire ; un fil vivant au-delà de `module.thread_stop_grace_ms` depuis la demande est compté une fois (`kind = thread_outlived_stop`), dit au journal avec son nom et la durée, puis sort de la liste. L'hôte ne joint jamais un fil et n'attend jamais au nœud S3. Pas de réveil propre : le contrôle se fait au prochain lot qui a lieu, et un fil perdu peut être dit tard quand tout dort ; c'est un diagnostic, rien n'en dépend. **Coût** : à l'arrêt seulement, le parcours de la table des minuteries (`task.max_timers` cases, des lectures atomiques) et de la liste des fils (sous le verrou que la table des fils prend déjà, hors de la frame) ; à chaque lot de la piste principale, le test d'une liste vide. **Réglage neuf** : `module.thread_stop_grace_ms`. Entier, en millisecondes, défaut 5 000. Provenance `reasoning:` : un fil dédié lit `should_stop` entre deux attentes bornées, et la plus longue attente d'arrêt qu'un design de P2 donne à un fil est la fermeture de l'appareil, `gpu.device.close_wait_ms`, 2 s par défaut ; la marge sépare un fil lent d'un fil perdu. Bornes 1 à 600 000. Machine `none`. Portée : l'hôte. Sources : projet, session, ligne de commande. Prise d'effet : immédiate, au prochain contrôle de la liste. Aucun niveau de rendu. Déclaré dans `ModuleStateSettings` (point 42) ; l'hôte le lit par ses propres ensembles changés au nœud S3. Essais : `a_thread_asked_to_stop_is_not_left_over`, `a_thread_not_asked_is_asked_and_counted`, `a_thread_outliving_its_grace_is_said_once`, `a_forgotten_timer_is_disarmed_and_counted` ; `module_restart_leaves_nothing` les reprend | §3.16 point 5, §4, §9 |
| 59 | (B4 ; **ajoute** au §3.7 et au §4) **Un module fournit des faits et en lit.** **Déclarer** : `ModuleDeclarations::fact(&mut self, name: &'static str)`, un fait entier ou une famille `préfixe.*`, chacun présent dans `KNOWN_FACTS` avec ce module pour fournisseur (`KnownFact::provider`, `reglages.md` amendement 22 point 1) ; `ModuleDeclarations::reads_fact(&mut self, name: &'static str)`, un fait ou une famille dont le module veut être prévenu en marche. La fusion des déclarations refuse : un fait absent de `KNOWN_FACTS` (`module.fact_unknown`), un fait dont le fournisseur inscrit n'est pas ce module (`module.fact_not_its_own`), un fait déclaré par deux modules (`module.fact_owned_twice`, les deux nommés). **Publier** : `PrepareContext::facts_out(&self) -> &FactOutbox` ; le module clone et garde la boîte (`Clone + Send + Sync`). `FactOutbox::publish(&self, name: &'static str, value: FactValue) -> Result<(), EngineError>` refuse un nom que le module n'a pas déclaré (`module.fact_not_declared`). Permis à tout moment **hors d'un pas** : préparation (les faits `gpu.*` de l'appareil trouvé), installation, nœud S3, fils du module (les faits `display.*` sur le fil des fenêtres). Le dernier publié d'un nom l'emporte. **Le chemin** : chaque module a dans le tableau partagé (`ModuleBoard`) une boîte de faits en attente (un `FactSet` sous un verrou court, avec un drapeau « en attente ») ; un drapeau commun dit qu'une boîte attend. `publish` pose la valeur, lève les deux drapeaux et réveille le conducteur par le réveil que la façade a posé une fois sur le tableau (`ModuleBoard::set_wake(WakeHandle)`). La façade dit `ServiceDemand::FACTS` quand le drapeau commun est levé, et relève les boîtes dans `ServiceSource::settings_entries` (`ModuleBoard::take_facts(&self, into: &mut FactSet)`), qui devient une entrée `SettingsEntry::Facts` du lot. Le relevé **ne prend jamais un verrou en attente** : une boîte que son module écrit à cet instant est laissée, avec son drapeau, au lot suivant. **Pourquoi un verrou court plutôt qu'une file** : un fait est un état, le dernier compte ; une file sans verrou perdrait des valeurs une fois pleine et demanderait un réglage de capacité. Le verrou n'est jamais pris sur un pas, et le relevé ne l'attend jamais. **À l'arrêt et à l'abandon**, l'hôte publie absents les faits du module (les faits entiers ; pour une famille, ceux du module que le registre tient). **Au démarrage**, les faits publiés pendant `prepare_all` partent dans le premier lot (la façade relève les boîtes avant lui). **Coût** : un lot qui n'a rien de publié paie une lecture atomique (le drapeau commun) ; une publication coûte le verrou, l'écriture du `FactSet` (une allocation pour un nom neuf, hors d'un pas) et un réveil. Essais : `a_fact_published_reaches_the_registry`, `a_fact_not_declared_is_refused`, `a_fact_of_another_provider_is_refused`, `facts_of_a_stopped_module_go_absent`, `nothing_published_costs_one_load` | §3.6, §3.7, §4 |
| 60 | (B4, le sens inverse) **Un module en marche apprend qu'un fait qu'il lit a changé** : `RunningModule::facts_changed(&mut self, changed: &[&'static str], facts: &FactSet, ctx: &mut ServiceContext<'_>)`, avec un corps vide par défaut. Il est appelé au nœud S3 du lot de la piste principale, après `settings_changed`, pour chaque module dont un fait lu (`reads_fact`) a changé, avec la liste des noms changés. **Comment** : le registre tient une génération des faits (`reglages.md` amendement 22 point 2). À chaque lot, S3 la compare à la dernière vue. Si elle a bougé, il compare, pour chaque fait lu par un module en marche, la valeur du registre à la dernière que l'hôte a vue (une copie par fait lu, gardée depuis la déclaration), puis prévient les modules concernés. La liste des noms changés se fait dans un tampon réservé à la déclaration (autant de places que de faits lus), sans allocation. C'est aussi ce que la relecture des besoins de `core-L6b` emploiera (point 43). **Coût** : au repos, une comparaison d'entiers par lot de la piste principale ; quand des faits ont changé, une comparaison par fait lu et un appel par module concerné. Essais : `a_module_is_told_the_facts_it_reads`, `a_fact_it_does_not_read_tells_it_nothing` | §3.7, §4 |
| 61 | (M2, M3 ; **précise** l'étape 4 de « Le démarrage en parallèle » du §3.7) **Une préparation rend toujours une issue, et ce qu'elle a ouvert se referme.** La tâche de préparation tient un **garde** : s'il est détruit sans que la tâche ait rendu son issue (panique avec le déroulement de pile, travail abandonné, ordonnanceur qui s'arrête), sa destruction rend l'issue « interrompue » (`module.prepare_interrupted`, code neuf au §9) ; l'attente de `prepare_all` et le nœud S3 la reçoivent comme un échec. Sous une construction `panic = "abort"`, il n'y a rien à rendre : le programme s'arrête. Aucun `unsafe`, aucun `catch_unwind` : la destruction du garde suffit. **Abandon** : chaque fois qu'une valeur préparée est jetée sans installation (préparation en échec ou interrompue, extinction demandée avant l'installation, échec d'un autre module du même rang, arrêt du moteur), l'hôte fait pour ce module ce qu'il fait après un `stop` : `close_owned` (point 58) et les faits rendus absents (point 59). L'état revient à « éteint » avec la cause `Failure` ; il ne reste jamais « en démarrage ». Essais : `panicking_preparation_fails_the_start`, `panicking_preparation_while_running_leaves_the_module_off`, `abandoned_preparation_closes_what_it_opened` | §3.7, §9 |
| 62 | (M8 ; **retire** du point 45 la phrase « Un module qui a plusieurs variantes déclare tous ses systèmes et garde inactifs ceux qu'il n'emploie pas ») **Un système déclaré est un nœud du graphe de pas tant que son module est allumé**, planifié à chaque pas. Un module dont une partie ne sert que sur certaines machines ou certains réglages la met dans **un autre module**, qui le requiert (`requires`) et que le projet allume ou non (`module.*.initial_state`, `needs`). Ainsi, ce qui ne sert pas n'est dans aucun graphe. Écarté : une présence par système (une lecture de plus par nœud et par pas, et une seconde règle de présence) ; laisser les systèmes inutiles finir sur place (un nœud planifié pour rien à chaque pas, DEC-080). Essai : sans objet (règle de découpage, relue par la conformité de chaque module) | §3.7 |
| 63 | (**précise** le point 39) `check_load_fingerprint(module: ModuleName, expected: &LoadFingerprint, found: &LoadFingerprint) -> Result<(), EngineError>` : inchangé. Essai : `load_fingerprint_mismatch_refused_readably` (déjà écrit) nomme le module | §4 |
| 64 | (**précise** le point 40) `memory_account` rend un `Result` et `family` existe : inchangés. Essais : `memory_account_twice_gives_the_same`, `families_and_their_budget_keys_come_from_the_modules` (déjà écrit) | §4 |
| 65 | (**précise** le point 45 pour ce qui est du contrat) `ModuleDeclarations::system(&mut self, decl: &'static SystemDecl)` ; `StartOutput` ne porte que des ressources (`resource(HeldResource)`) ; les nœuds de graphe d'un module n'existent pas en P1. Essai : `declared_systems_enter_the_graph_before_install` (les systèmes d'un module demandé sont dans `step_systems` avant son installation) | §4 |
| 66 | (**précise** les points 41 et 42 pour ce qui est du contrat) `PresentModule::needs` et `PresentModule::initial_state`, `InitialState { development, shipped }` et `InitialState::for_profile` : inchangés. Essai : `initial_state_follows_the_profile` | §4 |
| 67 | **Le bloc des signatures publiques du contrat** (remplace, au §4, le bloc `t3dd_module` pour ce qu'il nomme) : il est écrit à la fin de cet amendement (« Bloc du point 67 »). **Remplacé par le bloc du point 107** | §4 |
| 68 | (B1 ; **remplace**, au point 45, la règle « S3 n'arrête ni n'installe que si le lot porte des graphes de la génération courante » et la phrase sur `module_generation` ; **retire** le point 143 de `frame.md` amendement 20 point 182) **Un module allumé en marche s'installe, dans quelque ordre qu'arrivent ses graphes et la fin de sa préparation.** **Trois générations**, tenues dans le tableau partagé (`ModuleBoard`, des entiers atomiques) : la génération **voulue** (augmentée à chaque demande acceptée qui change le jeu voulu, par `ModuleBoard::request`, ou par l'hôte quand un échec éteint des modules) ; la génération **portée**, celle des graphes que le lot porte, que la façade pose sur l'hôte en le prêtant (`ModuleHost::lend(&mut self, carried: Option<u64>)`, appelé dans `ServiceSource::take`) ; la génération **en vigueur**, celle des derniers graphes liés et installés pour la piste principale, que la façade écrit au retour du lot (`ModuleHost::graphs_in_force(&mut self, generation: u64)`), seulement si le lot a rendu ses graphes liés (`bundle.graphs` vide) et sans refus d'installation (`bundle.step_graph_refused` vide). **Chaque demande est marquée** de la génération voulue au moment où elle est acceptée. **La règle de S3** : pour un module dont la demande est marquée g, S3 arrête (demande d'extinction) ou installe (demande d'allumage, préparation finie, requis allumés) **si la plus grande des générations portée et en vigueur atteint g** ; sinon le module reste `pending`. Ainsi, des graphes arrivés avant la fin de la préparation, liés au lot de leur arrivée, sont en vigueur quand la préparation finit, et S3 installe à ce lot-là. Une préparation finie avant les graphes attend le lot qui les porte, où S3 installe avant que S6 ne les lie. Une génération plus neuve qui garde le module (une autre demande entre-temps) l'atteint aussi. Les nœuds d'un module pas encore installé sont dans les graphes avec leur présence à « absent » : plan nul jusqu'à l'installation. **Liaison refusée après une installation** : si S6 refuse les graphes portés au lot où S3 a installé sur leur foi, le module est allumé sans ses systèmes jusqu'au lot qui les lie (le conducteur les représente au service suivant) ; la génération en vigueur n'avance pas ; c'est compté et dit (`module.installed_before_binding`, au journal). **Coût** : trois entiers atomiques ; à S3, une comparaison par module qui a une demande. Essais : `enable_installs_when_graphs_come_before_the_preparation_ends`, `enable_installs_when_the_preparation_ends_before_the_graphs`, `a_newer_generation_still_installs`, `disable_stops_when_its_graphs_come`, `a_refused_binding_keeps_the_generation_in_force` | §3.7 |
| 69 | (M6 ; **remplace** la forme `compile_track_graphs(&self, …)` des points 44 et 45) **Les graphes se compilent hors de l'hôte et hors du fil de la façade.** `ModuleBoard::graphs_wanted(&self) -> Option<u64>` : la génération voulue, si elle dépasse la dernière demandée à la compilation. C'est une lecture atomique du tableau partagé, que la façade fait dans `ServiceSource::pending` de la piste principale et à chaque `give_back`. Quand une génération attend et que l'hôte est chez la façade (au retour d'un lot, dans `give_back`), la façade prend `ModuleHost::graph_recipe(&self, generation: u64) -> GraphRecipe`, une **copie possédée** (`Send`) de ce qu'il faut compiler : la génération, les systèmes du jeu voulu avec leur drapeau de présence, les familles, les deux nœuds des modules (point 70). Elle poste un travail de fond (`JobSpawner`) qui compile le gabarit de pas et le gabarit de service par `GraphRecipe::compile(self, compiler: &GraphCompiler, step: StepTemplate, target: OwnedStepTarget, service: ServiceTemplate) -> Result<CompiledTrackGraphs, FrameError>` (`ordonnanceur.md` amendement 30 point 4, `frame.md` amendement 20 point 183) ; la cible possédée (types gelés, règles, mode d'autorité) est celle que la façade garde pour la piste. La fin du travail range les graphes chez la façade et réveille le conducteur. La façade dit alors `ServiceDemand::GRAPHS` et les met dans le lot suivant avec l'hôte (`lend(Some(g))`). L'hôte n'est jamais emprunté par le travail. Le fil de la façade ne compile qu'au démarrage, avant la première image (génération 1). **Réveils** : une demande acceptée lève déjà le drapeau de travail du tableau et réveille la piste par sa frontière (`frame.md` amendement 13 point 92 (f)) ; la fin d'une préparation et la fin d'une compilation réveillent le conducteur par le réveil posé sur le tableau (`ModuleBoard::set_wake`, point 59). **Coût** : une lecture atomique de plus par passage de `pending` sur la piste principale et par retour de lot ; la copie et la compilation ne se font qu'à un changement du jeu de modules, hors de la frame. Essai : `graph_recipe_compiles_without_the_host` (`graphs_wanted_reads_the_board` est rayé : la méthode est retirée par le point 129) | §3.7, §4 |
| 70 | (B2 ; **remplace**, au point 44, « seulement si au moins un module est présent », et **précise** le point 46) **Le nœud S3 est dans le graphe de service de la piste principale dès qu'un hôte des modules existe, même sans aucun module ; et l'hôte est prêté à chaque lot de la piste principale.** La façade (`core-L7b`) crée toujours un hôte, vide s'il le faut, et le met dans le lot de **chaque** lot de la piste principale (`ServiceSource::take`), qu'il ait ou non du travail de module. S3 est donc le seul preneur des ensembles changés (point 46) dans tout hôte qui a des pistes. Dans un hôte sans piste, c'est la boucle de service de `core-L7a` qui prend. **Garde-fou** : le nœud S3 tient le tableau partagé (`ModuleServiceNode { board: Arc<ModuleBoard> }`, posé à la construction par l'hôte). S'il ne trouve pas l'hôte dans un lot de la piste principale, il prend quand même les ensembles changés pour qu'aucune passe ne s'accumule, lève le drapeau `settings_missed` du tableau et le dit au journal (`module.host_not_lent`, erreur). Au premier lot qui porte l'hôte, S3 prévient le socle (`CoreSettingsSink`) puis chaque module en marche de **tous** leurs ensembles, tous champs marqués, comme à une installation. **Le vidage des modules** n'est dans le graphe principal que si au moins un module est présent : sans module, il n'y a rien à vider. **Coût d'un lot de la piste principale sans travail de module** (**remplace** le compte du point 44) : nœud S3 = un appel, une conversion de type, la lecture atomique de `ModuleBoard::pending`, l'échange de deux vecteurs et le test du vide (`take_changed_sets`), la comparaison de la génération des faits (point 60), le test de la liste d'attente des fils (point 58) ; ni horloge, ni allocation, ni verrou. Nœud du vidage des modules, s'il est là = un appel et le test de la demande `TRIM`. Une autre piste ne paie rien : aucun de ces nœuds n'est dans ses graphes (point 74). Essais : `a_host_without_modules_applies_a_core_setting`, `module_nodes_only_in_the_main_service_graph`, `a_lot_without_the_host_loses_no_set` | §3.7, §14 |
| 71 | (M1 ; **précise** le point 44 et la colonne « Budget » de la ligne S3 du §3.7) **L'échéance du nœud S3 et la règle du progrès.** L'horloge n'est lue que si S3 a du travail (une demande, une préparation finie, un ensemble changé ou un fait changé). L'échéance se compte **depuis l'entrée dans S3**. Elle vaut le plus petit de « maintenant + `module.install_budget_fraction` × budget du lot » et « fin du budget du lot ». **Au moins une unité** (un arrêt ou une installation) se fait à chaque passage, même quand S1 et S2 ont pris tout le budget du lot. Ensuite, S3 s'arrête entre deux unités dès que l'échéance est passée, et relève le drapeau de travail pour le lot suivant. Ainsi une commande de module finit toujours par se faire, au rythme d'au moins une unité par lot de la piste principale. Les `settings_changed` et `facts_changed` d'un même passage ne sont pas coupés : ils sont bornés par le nombre de modules et ne lisent pas de fichier. Un lot qui dépasse son budget par cette unité est compté par la frame comme tout dépassement (`frame.service.overrun`). Essais : `module_work_advances_under_a_loaded_lot`, `module_deadline_counts_from_its_own_start` | §3.7 |
| 72 | (M13 ; **remplace** dans la ligne `core-L7b` « ses `ServiceHooks` (qui appellent l'application du socle de `core-L7a` au point de service, et `World::apply_rules` sur les mondes rentrés quand `ecs.*` change) ») **Un seul chemin pour les réglages du socle quand l'hôte a des pistes : `CoreSettingsSink`**, appelé par S3, seul preneur. La façade y branche l'application de `core-L7a` (`apply_memory_settings`, `apply_journal_settings`, `apply_name_settings`, `Registry::apply_settings`, les réglages `task.*`). **Les règles de l'ECS** : quand un ensemble `ecs.*` a changé, le sink fait une fois les règles résolues (`EcsRules`) et les applique au monde de la piste principale par `ctx.world.apply_rules`. Pour chaque autre piste, il dépose la valeur dans la case de cette piste (une par piste, tenue par la façade, remplacée et non empilée) et lève son drapeau. Un nœud de la façade, `engine.service.world_rules`, que la façade met par `ServiceTemplate::with_node` (place `BeforeTrim`) dans le graphe de service de **chaque** piste qui n'est pas la principale, lit ce drapeau et applique les règles à son monde, au lot de service de sa piste qui suit. La façade dit la demande `ServiceDemand::FACTS` pour une piste dont le drapeau est levé, afin que son lot ait lieu. Il n'y a pas d'autre `ServiceHooks`. **Coût** : pour une piste qui n'est pas la principale, un appel et une lecture atomique par lot de service ; pour une piste sans lot, rien. Essais (`core-L7b`) : `core_settings_take_one_path`, `ecs_rules_reach_every_world` | §3.7, §14 |
| 73 | (M11 ; **ajoute** au §9) **Le sujet d'échec d'un allumage** : `module.start_failed {module, invocation, code}`, émis quand la préparation ou l'installation d'un module demandé par une commande échoue (dont `module.prepare_interrupted`, point 61). L'invocation est celle de la demande, 0 au lancement. C'est le sujet `failed` de l'attente `WaitOn::Ending` de `module.enable` (`commandes.md` amendement 42 point 2). Lot : `core-L6` (le sujet et son émission) ; `core-L6b` (l'attente). Essais : `start_failure_is_said_with_its_invocation` (`core-L6`) ; `enable_fails_on_its_event` (`core-L6b`) | §9 |
| 74 | (M12 ; **remplace** le point 144 de `frame.md`) **En P1, les modules vivent dans le monde de la piste principale seulement.** Le graphe de pas d'une piste qui n'est pas la principale (une piste de scène née par `scene.open {into: new_track}`, une piste appariée) ne porte **aucun** système déclaré par un module (`ModuleDeclarations::system`). Son graphe de service ne porte ni S3 ni le vidage des modules. Il peut porter les nœuds de modèle que d'autres designs y mettent : S4 de la scène (`frame.md` amendement 20 point 184), et le nœud des règles du monde (point 72). Le gabarit de pas d'une telle piste est compilé sans la recette des modules. **Une piste appariée** (`frame-L9`, `frame-L10`) qui doit jouer les mêmes systèmes que la principale demande une installation par monde. Ce n'est pas écrit en P1 : avant `frame-L9` et avant tout module de P2 dont les systèmes doivent tourner hors de la piste principale, un amendement de `core.md` et `frame.md` dit comment un module s'installe dans chaque monde. **Coût** : aucun pour une piste qui n'est pas la principale. Essai : `a_second_track_runs_no_module_system` (`core-L7b`) | §3.7, §3.12 |
| 75 | (M7 ; **remplace** le point 50 ; DEC-101 : « choisi mais éteint, aucune mémoire prise ») **Les copies publiées des ensembles d'un module n'existent que tant qu'il est allumé.** Une piste qui naît (`track_born`) ne reçoit que les copies du socle et des modules allumés. À l'installation, après `install` réussi, S3 insère dans le monde la copie de chaque ensemble du module, faite des valeurs du registre pour la piste à cet instant (`SettingsRegistry::published_copy(track, set)`, `reglages.md` amendement 22 point 4), qui comptent déjà toute version close au même lot. À l'arrêt, après `stop`, S3 la retire (`World::remove_settings_copy`, `ecs.md` amendement 31 point 42). À la frontière d'un pas (étape 1c), une version qui touche un ensemble sans copie dans le monde (module éteint) est sautée pour cet ensemble. La copie insérée a déjà ces valeurs, et une version plus ancienne réappliquée l'est sans effet. **Coût** : une allocation par ensemble et par allumage, au nœud S3, hors d'un pas ; à l'étape 1c, rien de plus qu'aujourd'hui pour un ensemble présent, et un test qui saute pour un ensemble absent. **Écart temporaire, dit** : d'ici le lot `copies-modules`, toutes les copies restent dans chaque monde (quelques centaines d'octets par ensemble et par monde), ce que fait le code de `core-L6`. Le lot `copies-modules` le lève avant la porte de P1 ; aucun lot de la fenêtre n'en dépend. Essais (`copies-modules`) : `an_off_module_has_no_copy`, `a_copy_inserted_at_install_holds_the_last_values`, `a_version_for_an_absent_copy_is_skipped` | §3.7, §3.9 (`reglages.md`) |
| 76 | (m1 ; **aligne** le texte sur les points 65 et 75) Au §3.7, tableau des étapes : la ligne `declare` gagne « ses systèmes (`system`), les faits qu'il fournit et ceux qu'il lit (`fact`, `reads_fact`) » ; la ligne `install` remplace « systèmes et nœuds à inscrire, ensembles de réglages publiés » par « ressources dans le monde ; ses copies de réglages, l'hôte les insère après lui (point 75) ». Dans « Qui assemble ce que porte `StartOutput` », « la sortie d'un module porte ses déclarations de systèmes (`&'static SystemDecl`) et ses nœuds » devient « les systèmes d'un module viennent de ses déclarations (point 65) ; sa sortie ne porte que ses ressources ». Au §4, le commentaire de `StartOutput` devient « resources only » ; le §13 (« Réponses du mainteneur », la ligne qui décrit `StartOutput`) suit | §3.7, §4, §13 |
| 77 | (m2 ; **remplace**, au §3.7 « Le lot de service », « la réponse est `pending` avec un numéro de travail ») « la réponse est `pending` et porte l'invocation de la demande, que nomment `module.started`, `module.stopped`, `module.start_failed` et `module.list_changes` (`commandes.md` amendement 42 point 2) » | §3.7 |
| 78 | (m3 ; **remplace** au §3.7 « tâche en boîte de la bande `Deferred` (`spawn_boxed`) » et « dès qu'il est accepté ») **Où et quand tourne une préparation** : un travail de fond à une étape (`JobSpawner::spawn_job`), marqué bloquant (il lit des fichiers), priorité `Normal` (un allumage demandé se voit). Il est posté par le nœud S3 du premier lot de la piste principale qui suit l'acceptation de la demande ; au démarrage, par `prepare_all`. Délai ajouté : au plus un lot de service de la piste principale. Essai : `preparation_is_posted_at_the_next_service` | §3.7 |
| 79 | (m5 ; **réécrit** la ligne `module.<nom>.initial_state` du tableau des réglages du §9, colonne « défaut ») « `on` pour la déclaration, origine `reasoning:` ; chaque clé prend le défaut du manifeste de son module pour le profil de lancement (`initial-state`, `InitialState::for_profile`), origine `manifest: initial-state` (point 42) ; `link` : `development = on`, `shipped = off` dans son manifeste ». Les autres colonnes ne changent pas | §9 |
| 80 | (m7 ; **précise** le point 46) S3 recopie les rangs que rend `take_changed_sets` dans un tampon de l'hôte, réservé au gel à la taille du nombre d'ensembles, sans allocation, avant de lire le registre. Il appelle `service.registry_mut().set_module_on(name, on)` à chaque installation et à chaque arrêt (la phrase « si le registre lui est prêté en écriture ; sinon l'auteur le dit » est retirée : `registry_mut` existe). Essai : `set_change_reaches_its_module_without_allocation` | §3.7 |
| 81 | (m10 ; **aligne** `gpu.md` et `presentation.md`, lignes `gpu.md` amendement 8 ligne 41 et `presentation.md` amendement 5) Les lots de P2 qui emploient `t3dd_module` ouvrent leurs fils et leurs minuteries par `ModuleOpener` (point 57), jamais par `Scheduler` ; ils déclarent leurs systèmes par `ModuleDeclarations::system` (point 65) et leurs faits par `fact`, et publient par `FactOutbox` (point 59). L'état `Blocked` est rempli par l'hôte à partir de `core-L6b` (point 43) : un essai de P2 qui l'attend part après `core-L6b` | §3.7 |
| 82 | (m11) **La page du manuel des modules** (`docs/manual/modules.md`, neuve, en anglais) est au lot `core-L6`. Elle dit le contrat, le cycle de vie, les commandes `module.*`, les sujets, les réglages du domaine `module`, ce qui est suivi à l'arrêt, et les deux écarts temporaires (points 48 et 49) tant qu'ils durent. `core-L6b` et `commandes-L15` la mettent à jour quand ils lèvent ces écarts | §14 |
| 83 | (m12 ; **précise** la ligne `trim` du tableau du §3.7) **Le vidage d'un module se fait d'un tenant**, dans son appel (`RunningModule::trim`). `TrimReport` ne porte pas de reste. Le nœud du vidage des modules s'arrête entre deux modules quand la part du lot est passée. Il garde dans l'hôte le rang du suivant (un curseur) et lève le drapeau « vidage inachevé » du tableau. La façade dit `ServiceDemand::TRIM` au lot suivant, qui reprend au curseur. La phrase « un `trim` inachevé le dit dans son `TrimReport` et reprend au service suivant » est retirée pour les modules ; elle reste vraie pour les magasins du monde. Essai : `module_trim_resumes_at_its_cursor` | §3.7 |
| 84 | (M9) **Ce que `core-L6` touche hors de `crates/t3dd_module/**`, nommé** (remplace les listes des points 44, 50 et 53 et de la ligne du plan) :<br>• `t3dd_frame` : `src/service/template.rs` ; `src/service/mod.rs` (les exports) ; `src/step/template.rs` (`compile_with`, `frame.md` amendement 20 point 183) ; `tests/l3b_cases/service_nodes.rs` (neuf) et sa ligne dans `tests/l3b_cases/mod.rs`. Le champ `CompiledTrackGraphs::module_generation` n'existe plus (`frame.md` amendement 20 point 182), donc `tests/l3b_cases/birth.rs` ne bouge pas.<br>• `t3dd_tasks` : `src/opener.rs`, `src/threads.rs`, `src/timer.rs`, le fichier de l'état du participant (l'auteur le nomme avant d'écrire), `src/graph/api.rs` (`GraphCompiler`), `src/lib.rs`, `tests/l9_opener.rs` (neuf).<br>• `t3dd_settings` : `src/registry/mod.rs` (`changed_set`, `facts_generation`), `src/registry/engine.rs` (`facts_generation`), `src/commands/catalog.rs` (la sorte d'origine `manifest`, à côté de `KEY_DEFAULT_ORIGIN_KIND`), `src/commands/search.rs` (la jointure `named_constants` qui ne cherche pas de constante pour cette sorte), `tests/changed_set_by_rank.rs`, `tests/facts_generation.rs`, `tests/key_default_from_manifest.rs` (neufs).<br>• `t3dd_project` : `src/catalog.rs`, `src/generate.rs`, et leurs essais dans `tests/project/` (l'auteur nomme les fichiers qui construisent un `PresentModule` ou lisent un catalogue).<br>• `docs/manual/modules.md` (neuf).<br>**`core-L6b`** ne touche que `crates/t3dd_module/**` : « `engine.info` dit les modules bloqués » passe à `core-L7b`, qui possède les commandes `engine.*` | §14 |
| 85 | (la conformité d'`ordonnanceur.md` amendement 29 ; **précise** le point 58, qui garde la règle du point 47) La règle « aucune voie d'inscription sans sa sorte au registre de l'arrêt » ne vise pas ce qui se ferme en tombant : une voie, une inscription d'amorçage (`Priming`). | §3.7 |
| 86 | **Conformité du contrat repris (points 56 à 67, `ordonnanceur.md` amendement 30 points 1 à 3, `reglages.md` amendement 22 points 1 et 2), 2026-11-29 : non conforme, mais proche** : deux bloquants, neuf majeurs, onze mineurs, dans des règles et non dans les signatures. **Les signatures du bloc du point 67 tiennent et se codent** ; les lots `gpu-L1` et `entrees-L1` écrivent leur module contre elles. **Ne se codent pas avant leur retouche** : (a) le refus d'ouvrir un fil ou une minuterie dans un pas (`task.open_in_step`, `ordonnanceur.md` amendement 30 point 1) : l'ordonnanceur ne sait pas, tel qu'il est, qu'une tâche est dans un pas, et le refus coûterait à chaque pas ; (b) la phrase « aucun `catch_unwind` » du point 61 : une préparation qui panique tuerait son worker et figerait l'arrêt. À retoucher aussi : la demande d'arrêt d'un fil garde le plus grand numéro de génération ; la poignée d'ouverture ne tient pas l'ordonnanceur en vie ; la poignée et la boîte de faits sont révoquées à l'arrêt ; un fil dédié qui panique rend sa place ; les fichiers hors exceptions sont nommés ; les lignes `gpu.*` et `display.*` des faits connus ont un lot. Un architecte écrit ces retouches. **Retouches versées : points 88 à 114** | §3.7 |
| 87 | (la seconde relecture d'`ordonnanceur.md` amendement 29 ; **précise** le point 57, ligne `enlist_priming` de `ModuleOpener`) L'inscription d'une tâche d'amorçage se fait **hors de tout lot** : depuis une préparation ou un fil du module, jamais depuis `install`, `settings_changed`, `facts_changed` ni `stop`, qui tournent au nœud des modules du lot de service, ni depuis un pas (`ordonnanceur.md` amendement 31 point 17 : aucune attente sur le verrou des inscripteurs sur le chemin d'une frame). Le refus à l'exécution (`task.priming_in_lot`) se code avec le moyen que la retouche du point 86 (a) donnera. La phrase du point 57 qui permet d'ouvrir depuis ces appels garde sa valeur pour les autres ouvertures, et non pour l'amorçage | §3.7 |
| 88 | (B1 ; **remplace**, au point 57, « dans un nœud d'un graphe de pas, `TaskOpener` refuse avec `task.open_in_step` » et l'essai `opener_refuses_inside_a_step`) **Un pas ne peut pas atteindre une ouverture ni une publication, par construction, et sans rien payer.** `ModuleOpener` et `FactOutbox` sont `Clone + Send` mais **pas `Sync`** (un champ marqueur `PhantomData<Cell<()>>`, en Rust sûr). Une ressource et un composant du monde doivent être `Sync` (`Resource: Any + Send + Sync`), et une fonction de système n'atteint que le monde et des statiques, qui doivent être `Sync` eux aussi. Un système de pas ne peut donc tenir ni une poignée ni une boîte : le compilateur le refuse. Un module les garde dans sa valeur préparée, dans son état de marche (`Send` suffit) ou les déplace dans la fermeture d'un de ses fils. Le nœud S3 (`install`, `settings_changed`, `facts_changed`, `serve`, `stop`) et les fils du module les emploient librement. **Aucun refus à l'exécution, aucune marque de fil, aucune écriture par pas** : le code `task.open_in_step` est retiré (`ordonnanceur.md` amendement 30 point 5). Il reste une règle de relecture : un module ne range jamais une poignée dans une variable de fil (`thread_local!`) que lirait un système. Essais : `opener_cannot_be_held_by_the_world`, `outbox_cannot_be_held_by_the_world` (essais de compilation refusée), `opening_at_the_service_node_is_allowed` | §3.7, §4 |
| 89 | (B2 ; **remplace** au point 61 « Aucun `unsafe`, aucun `catch_unwind` : la destruction du garde suffit ») **Une préparation qui panique est attrapée par la tâche qui la porte.** La tâche de préparation appelle `prepare` dans `std::panic::catch_unwind(AssertUnwindSafe(…))` : c'est l'interface sûre de la bibliothèque standard, sans `unsafe`, sur un chemin froid (une fois par allumage), comme l'amorçage (`ordonnanceur.md` amendement 29 point 6). Une panique rend l'issue `module.prepare_interrupted` (avec « panique : oui » dans le journal). Le worker revient à sa boucle, et la place du travail se libère normalement. La valeur préparée est perdue ; ce que la préparation a ouvert est refermé par la règle de l'abandon (point 61). **Le garde reste** pour l'abandon d'un travail qui n'a jamais tourné (point 91). Sous `panic = "abort"`, le programme s'arrête, comme pour toute panique. Essai `panicking_preparation_fails_the_start`, étendu : le nombre de workers vivants est le même avant et après, et `Scheduler::stop` revient | §3.7 |
| 90 | (M1 ; **précise** `ordonnanceur.md` amendement 30 point 2) la demande d'arrêt d'un fil fait **monter** le mot d'arrêt de sa place, jamais redescendre (`ordonnanceur.md` amendement 30 point 6) ; un fil lit sa demande en comparant ce mot à sa propre génération | §4 |
| 91 | (M2 ; **précise** le point 61, « ordonnanceur qui s'arrête ») `TaskOpener` tient l'état partagé de l'ordonnanceur par un `Weak` (`ordonnanceur.md` amendement 30 point 7). Une préparation en file au moment de l'arrêt ne tient donc pas l'état qui la tient. Elle tombe avec la table, et son garde rend l'issue « interrompue », que l'hôte reçoit s'il attend encore. Essai : `a_queued_preparation_falls_at_scheduler_stop` | §3.7 |
| 92 | (M3 ; **précise** les points 57 à 59 et 61) **Chaque vie d'un module a un numéro, et ses poignées meurent avec elle.** L'hôte numérote chaque allumage (`instance`, un `u32` qui monte). `ModuleOpener` et `FactOutbox` portent (module, instance) et lisent dans le tableau partagé l'instance vivante du module (une lecture atomique par ouverture ou par publication). Après le retour de `stop`, ou à l'abandon, l'hôte fait dans cet ordre : (1) il **révoque** l'instance (l'instance vivante passe à « aucune ») ; (2) il prend le verrou de la boîte de faits du module, la vide et la jette ; (3) il appelle `close_owned` ; (4) il publie absents les faits du module, ceux du registre et ceux trouvés dans la boîte vidée. **Une poignée révoquée** refuse toute ouverture et toute publication (`module.handle_revoked`). Pour fermer la course : `publish` lit l'instance **sous le verrou de la boîte**, et une ouverture relit l'instance **après** avoir ouvert ; si elle a été révoquée entre-temps, la poignée prie aussitôt le fil qu'elle vient de lancer (ou désarme la minuterie) et rend le refus. Rien d'une vie passée ne survit à `close_owned` sans être prié ou désarmé. Les fils sont marqués (module, instance) dans la table des fils (`ordonnanceur.md` amendement 30 point 8) ; les minuteries, par leur module (la table le porte déjà), puisque celles d'une vie passée ont été désarmées à son arrêt. **Coût** : une lecture atomique par ouverture et par publication ; rien sur un pas. Essais : `opener_refused_after_stop`, `a_fact_published_after_stop_is_refused`, `an_opening_racing_the_stop_is_closed` | §3.7, §4 |
| 93 | (M4 ; **ajoute** au contrat) **Le travail d'un module au point de service.** `RunningModule::serve(&mut self, ctx: &mut ServiceContext<'_>)`, avec un corps vide par défaut, est appelé au nœud S3 du lot de la piste principale pour chaque module dont le drapeau de service est levé, après `facts_changed`. `ModuleOpener::request_service(&self)` lève ce drapeau dans le tableau, lève le drapeau de travail et réveille le conducteur (le réveil posé sur le tableau, point 59), depuis n'importe quel fil du module ou depuis S3. Un `serve` compte comme une unité pour l'échéance de S3 (point 71) : au moins une unité par passage, et ce qui reste attend le lot suivant, son drapeau toujours levé. Un module qui demande un service à chaque image paie un lot de service à chaque image : c'est voulu, et c'est dit. **Coût au repos** : rien de plus que la lecture de `ModuleBoard::pending`, déjà faite. Ce que `gpu.md` §5 demande en plus (un nœud propre au répartiteur dans le lot de service, la poignée de demande d'image donnée à l'installation) entre par un amendement nommé au départ de `gpu-L2` et `gpu-L3`, sans toucher ce contrat. Essais : `serve_is_called_when_asked`, `serve_is_not_called_at_rest` | §3.7, §4 |
| 94 | (M5 ; **remplace** dans le point 57 et dans `ordonnanceur.md` amendement 30 point 1 « la fiche du fil porte son module ») le propriétaire d'un fil (module, instance) est rangé **à côté** de la fiche, dans un tableau parallèle de la table des fils, sous le même verrou (`ordonnanceur.md` amendement 30 point 8). `ThreadRecord` ne change pas, et aucune de ses constructions (`participant/attached.rs`, `participant/worker.rs`, `participant/scheduler.rs`) ne bouge | §4, §14 |
| 95 | (M5 ; **précise** le point 59) la règle des noms de faits est écrite **une fois**, dans `t3dd_settings` : `name_matches` et `known_fact` (`fact.rs`) deviennent publiques (`reglages.md` amendement 22 point 6). Les refus de la fusion des déclarations, la publication, l'absence d'une famille et `reads_fact` l'appellent | §3.6, §4 |
| 96 | (M5) **Les lignes des faits connus ont leur lot.** La ligne `gpu.*` de `KNOWN_FACTS` (fournisseur `gpu`) est écrite par `gpu-L1`. Les lignes `display.*` et `platform.a11y.screen_reader` (fournisseur `window`) sont écrites par `fenetre-L1`. Chacune par exception sur `crates/t3dd_settings/src/fact.rs`, ses seules lignes. Ces lots fusionnent après `core-L6`, qui touche le même fichier pour la seule visibilité de deux fonctions (point 95) : les lignes ne se recouvrent pas | §14 |
| 97 | (M6 ; **remplace** dans le point 57 l'entrée `enlist_priming` de `ModuleOpener`, et **précise** `ordonnanceur.md` amendement 31 point 12) `core-L6` écrit `ModuleOpener` **sans** `enlist_priming`. `modules-amorcage` l'ajoute dans `crates/t3dd_module/src/opener.rs` (exception), après `core-L6` et `tasks-amorcage`, avec la signature de l'amendement 31 point 12. Le point 54 se lit avec `ctx.opener().enlist_priming(…)`. La ligne `modules-amorcage` du plan, `ordonnanceur.md` amendement 29 point 10 (déjà remplacé par l'amendement 31 point 12) et `gpu.md` amendement 8 ligne 40 sont accordées (point 109, `gpu.md` amendement 8 ligne 43) | §4, §14 |
| 98 | (M7 ; **précise** le point 60) **Aucun fait lu n'est perdu, famille comprise.** (a) **À l'installation** : après `settings_changed` (tous champs marqués), l'hôte compare les faits lus par le module à la copie que sa préparation a reçue (`PrepareInputs`) ; si l'un diffère, `facts_changed` est appelé aussitôt avec ceux-là. (b) **Ce que porte `changed`** : les noms **déclarés** par `reads_fact`, tels quels ; pour une famille, le motif (`platform.a11y.*`), jamais le nom d'un membre ; le module lit les membres dans `facts`. (c) **Une famille** : l'hôte garde, par motif lu, une empreinte de 64 bits (le hachage rapide des tables, `FastHash` ; deux valeurs différentes ont la même empreinte une fois sur 2^64 environ, et le module n'est alors pas prévenu de ce seul changement ; amendement 25 point 238) des noms et valeurs de ses membres, prise sur la plage triée du `FactSet` (les noms d'une famille y sont contigus). Il la refait seulement quand la génération des faits a bougé, pour un coût proportionnel au nombre de membres. Un fait seul garde sa copie. Les tailles sont connues à la déclaration : une case par motif ou par nom déclaré, et le tampon `changed` a autant de places. Essais : `a_fact_changed_during_preparation_is_told_at_install`, `a_family_member_change_tells_its_pattern` | §3.7, §4 |
| 99 | (M8) un fil dédié qui panique rend sa place : la libération de sa place est dans un garde que le déroulement de pile détruit (`ordonnanceur.md` amendement 30 point 9). `ThreadWatch::is_finished` devient vrai, et l'hôte ne le compte pas comme `thread_outlived_stop` | §4 |
| 100 | (M9 ; besoin de `presentation.md`, « un rallumage attend la fin de l'ancien fil ») `ModuleOpener::earlier_threads_alive(&self) -> u32` : le nombre de fils encore vivants de ce module ouverts par une vie **précédente** (instance plus petite). C'est un parcours de la table des fils sous son verrou, hors d'un pas. La préparation d'un rallumage le lit ; tant qu'il n'est pas nul, elle cède (`should_yield`) et relit, bornée par le délai d'arrêt du module (point 101), au-delà duquel elle échoue avec `module.earlier_thread_alive`. Essai : `a_restart_sees_the_earlier_thread_end` | §3.7, §4 |
| 101 | (m2, m6 ; **remplace** le réglage et la règle de compte du point 58) **Le délai d'un fil prié, et le seul compte d'un fil.** (a) Après `stop` et `close_owned`, **tout fil vivant** du module, qu'il ait été prié par le module ou par l'hôte, passe dans la liste d'attente. Il n'est compté que **s'il vit encore après son délai** (`thread_outlived_stop`). Un fil qui finit seul peu après, parce que son module a fermé son canal, n'est donc jamais compté. Le compte `thread_not_asked` disparaît ; le manuel dit que `stop` prie ses fils. (b) **Le délai** = la valeur courante du réglage que le module nomme par `ModuleDeclarations::stop_wait(setting: &'static str)` (un réglage à lui, en millisecondes : `gpu` nomme `gpu.device.close_wait_ms`, qui suit `gpu.watch.hang_ms`), **plus** la marge `module.thread_stop_grace_ms`. Sans `stop_wait`, la marge seule. Un hôte d'outil qui relève l'attente de la carte relève donc le délai avec elle, sans faux compte. (c) **Le réglage**, tel qu'il se verse dans la table « Réglages » du §9 : `module.thread_stop_grace_ms` ; description « Margin added to the time a module's threads may take to end after its stop, before a thread still alive is reported » ; entier, en millisecondes ; défaut 1 000 ; provenance `reasoning:` (un fil prié sort à sa prochaine lecture de `should_stop`, entre deux attentes que son module borne lui-même par `stop_wait` ; une seconde couvre l'ordonnancement d'une machine chargée) ; bornes 1 à 600 000 ; machine `none` ; portée `global` ; sources projet et session ; prise d'effet immédiate, au prochain contrôle de la liste ; aucun niveau de rendu ; déclaré dans `ModuleStateSettings`. Essais : `a_thread_ending_after_its_channel_closes_is_not_counted`, `stop_wait_extends_the_grace` | §3.16 point 5, §9 |
| 102 | (m11 ; **ajoute** au §3.7) **`stop` ne bloque pas.** Ce qui doit attendre (fermer un appareil, vider une file du système) se fait sur un fil du module, que `stop` prie, puis `stop` rend la main. La fin se lit par la liste d'attente (point 101). L'hôte ne mesure pas la durée de `stop`, mais elle compte dans l'échéance de S3 (point 71). La fermeture de l'appareil de `gpu` passe à son fil de veille (`gpu.md` amendement 8 ligne 44) | §3.7 |
| 103 | (m7) **Un fil par fenêtre, par sortie ou par appareil** : `ModuleOpener::spawn_dedicated_indexed(&self, spec: DedicatedSpec, index: u32, body)`. La table des fils, `task.thread.list` et `DedicatedContext::index()` montrent `<nom>-<index>`. Le nom donné au système reste le nom statique du `DedicatedSpec`, qui borne déjà la longueur, si bien que l'interface du fournisseur de fils ne change pas. Essai : `indexed_threads_are_listed_by_index` | §4 |
| 104 | (m5 ; **précise** le point 61) l'abandon garde la **cause de ce qui l'a provoqué** : `Command { invocation }` pour une extinction demandée avant l'installation, `HostStop` pour l'arrêt du moteur, `Failure` seulement pour un échec ou une panique | §3.7 |
| 105 | (m8) **Les faits publiés pendant `prepare_all` sont vus par les rangs suivants.** Entre deux rangs, `prepare_all` appelle un rappel de la façade (`between_ranks: &mut dyn FnMut(&ModuleBoard)`, signature de l'hôte, non du contrat). La façade y relève les boîtes et applique les faits au registre. La copie des faits que reçoit une préparation est prise au moment où elle est postée, donc après. Essai : `a_later_rank_sees_facts_of_an_earlier_one` | §3.7 |
| 106 | (m1, m4, m9, m10, m3) **retouches de texte**. Point 56 : « celui du bloc de la point 67 » devient « celui du bloc du point 67 ». Point 59, le coût : « une lecture atomique (le drapeau commun) à chaque tour du conducteur, dans `ServiceSource::pending` de la piste principale ». Point 58, le coût : « quand la liste d'attente n'est pas vide, une lecture de l'horloge par lot ». `task.thread.list` montre le module propriétaire d'un fil et sa vie (`ordonnanceur.md` amendement 30 point 8). Point 62 : « une partie qui ne sert que sur certaines machines, ou selon un réglage **lu au lancement** » ; une partie qui suit un réglage en marche reste dans le module et lit sa copie. `ThreadWatch` offre `is_finished`, `stop_requested`, `request_stop` et `name` (bloc du point 107) | §3.7, §4 |
| 107 | **Le bloc du point 67 est remplacé par celui-ci** (esquisse de signatures, aucun corps) : voir « Bloc du point 107 », à la fin de cet amendement. **Remplacé par le bloc du point 155** | §4 |
| 108 | (B1, B2, M1 à M9 ; **précise** la ligne `core-L6` du plan) Exceptions de `core-L6` en plus du point 84 : dans `crates/t3dd_settings/src/fact.rs`, la seule visibilité de `name_matches` et `known_fact` ; dans `crates/t3dd_tasks/src/threads.rs`, le tableau des propriétaires, le mot d'arrêt qui monte, le garde de libération et l'index. **Retirée** : l'exception sur « le fichier de l'état du participant » (plus de refus dans un pas) | §14 |
| 109 | (M6) ligne `modules-amorcage` du plan : « `PrepareContext::enlist_priming` » devient « `ModuleOpener::enlist_priming` » ; fichiers : `crates/t3dd_module/src/opener.rs` au lieu de `src/prepare.rs` ; l'exception sur `crates/t3dd_tasks/src/opener.rs` reste | §14 |
| 110 | (besoin de `gpu-L1` : « passer de bloqué à prêt sur un avis extérieur » ; **précise** le point 43 et l'état `Blocked`) **Une préparation peut se dire bloquée, et repartir d'elle-même.** `PrepareContext::blocked(&mut self, capability: &'static str, reason: ErrorMessage, keep: Option<Box<dyn Any + Send>>) -> EngineError` : la préparation rend l'erreur qu'il donne (code `module.blocked`). L'hôte met alors le module à `Blocked { capability }`, émet `module.blocked {module, capability, reason}` et garde `keep`. Il **ne révoque pas** l'instance : la poignée, la boîte de faits et les fils ouverts restent vivants, par exemple un fil qui guette l'arrivée d'une carte. Quand ce fil appelle `request_service` sur sa poignée gardée, l'hôte reposte la préparation **de la même instance** au lot suivant ; elle reprend ce qu'elle avait gardé par `take_kept`. Si elle réussit, l'hôte émet `module.unblocked` et installe comme pour tout allumage (point 68). Une extinction demandée pendant le blocage est un abandon (points 61 et 92) : révocation, fermeture, `keep` jeté. Le blocage par les besoins (`needs`) reste à `core-L6b`, et emploie le même état et les mêmes sujets. Les sujets `module.blocked` et `module.unblocked` passent de `core-L6b` à `core-L6`. **Coût** : rien sur un pas ; un module bloqué ne coûte que ce qu'il garde. Essais : `a_blocked_preparation_restarts_on_request`, `a_blocked_module_disabled_closes_what_it_kept` | §3.2, §3.7, §4, §9 |
| 111 | (besoin de `gpu-L1` : le jeu de clés `gpu_path_capabilities`) `ModuleDeclarations::setting_keys(&mut self, keys: &'static str, list: Vec<DeclaredKey>)` : les clés d'un jeu de clés que déclare le module, dans l'ordre. C'est pur : deux appels donnent la même liste. L'hôte les rend à la façade, qui les passe à `SettingsBuilder::declare_keys` avant le gel, comme les clés des familles et de `module.*.initial_state` (`core-L7b`). Un jeu de clés déclaré par deux modules est refusé (`module.declared_twice`). Essai : `module_setting_keys_reach_the_builder` | §4 |
| 112 | (besoin de `gpu-L1` : ses codes ; le §3.7 le demandait déjà, « ses codes d'erreur ») `ModuleDeclarations::error_codes(&mut self, codes: &'static [&'static ErrorCode])` : la liste que la crate du module écrit déjà (`codes::ALL`) ; l'auteur reprend la forme exacte de ces listes. La fusion refuse un code déjà déclaré par un autre module ou par le socle, en nommant les deux ; `error.*` les liste. Essai : `a_code_declared_twice_is_refused` | §3.7, §4 |
| 113 | (besoins de `gpu-L1` : l'état que lisent ses commandes ; ce que ses commandes demandent) **L'état du module que lisent ses commandes** est une ressource du monde de la piste principale, posée par `install` (`StartOutput::resource`) ; ses commandes l'atteignent par `with_module_state` (`t3dd_command`, déjà là). Cette ressource ne tient ni poignée ni boîte (elles ne sont pas `Sync`, point 88) ; elle peut tenir un `ServiceRequester` (point 138) ou un `TopicEmitter` (point 195), qui sont `Sync` et n'ouvrent rien. **Une commande qui demande quelque chose au module** (ouvrir, fermer) l'écrit dans cette ressource. Le module la lit dans `serve` ; il la relit aussi à chaque service qu'il a demandé, ou au prochain lot de la piste principale si la commande lève le drapeau de travail du tableau. `gpu.device.open` et `gpu.device.close` sont un allumage et une extinction du module (`module.enable`, `module.disable`), que `gpu.md` nomme ainsi | §3.7 |
| 114 | (besoin de `gpu-L1` : « arrêter puis relancer à chaud le module et ceux qui le requièrent » ; **précise** le point 27) La réouverture en cascade (`module.reopen`) est le chemin d'un réglage dont la prise d'effet est `reload(module)`. Quand une passe laisse en attente une valeur de cible `Module(nom)` (`SettingsService::pending_reloads`), S3 lance la réouverture de ce module, puis pousse `Reloaded` une fois le module réinstallé. Lot : `modules-reouverture` (déjà prévu, après la porte de P1 et `core-L7b`, avant `gpu-L8`). Pour la première fenêtre, les réglages de la carte gardent leur défaut ou se donnent au lancement ; aucun lot de la fenêtre n'en dépend | §3.7 |
| 115 | **Conformité de la reprise de l'hôte (points 68 à 84 et ce qu'ils demandent aux autres designs), 2026-11-29 : non conforme** : deux bloquants, douze majeurs, quatorze mineurs. **Se codent tout de suite** : `GraphCompiler`, `compile_with` (en gardant l'argument du crochet de piste), `with_node` et `is_main` ; le nœud des modules toujours présent, l'hôte prêté à chaque lot, le garde-fou `settings_missed` ; le trait `CoreSettingsSink` ; l'échéance du nœud et l'unité garantie par passage ; le tampon des rangs et `set_module_on` ; `module.start_failed` et le curseur du vidage ; le catalogue v2 et l'origine `manifest` ; la page du manuel. **Ne se codent pas avant leur retouche** : (a) la règle des générations des points 68 et 69 : elle se bloque quand des graphes n'entrent jamais en vigueur (une compilation qui échoue, une installation refusée que le conducteur jette, une autorité réessayée), et des modules resteraient « en démarrage » ou allumés sans leurs systèmes ; (b) ce qui relance le nœud des modules quand un lot porte ses graphes ; (c) le contenu de la cible possédée de la compilation en travail de fond ; (d) le point 72 pour les règles de l'ECS : elles arrivent déjà à chaque monde au début du pas, datées, par piste, et deux de leurs réglages portent la marque `simulation` : le puits des réglages du socle ne s'en charge pas. Un architecte écrit ces retouches. **Retouches versées : points 116 à 130** | §3.7 |
| 116 | (B1, Ma, Mb ; **remplace** les points 68 et 69 sur les générations, et **retire** `ModuleHost::lend(carried)`) **S3 n'installe que sur des graphes en vigueur ; un seul jeu de graphes de la piste principale est en vol à la fois.** **Générations**, dans le tableau partagé : la génération **voulue**, augmentée par une demande acceptée qui change l'état voulu d'un module (une demande qui annule la précédente l'augmente aussi : l'état voulu se lit sur la demande, et le raccourci du point 153 (4) la règle sans rien compiler), ou par l'hôte quand un échec éteint des modules ; et la génération **en vigueur**, celle du dernier graphe de pas **installé** sur la piste principale. Chaque demande est marquée de la génération voulue à son acceptation. **Installer** : S3 installe un module demandé allumé, préparé, aux requis allumés, quand la génération en vigueur atteint sa marque ; jamais sur la foi de graphes seulement portés. L'installation vient donc au lot qui suit l'installation des graphes, une période de service plus tard. **Arrêter** n'attend aucun graphe : la présence du module passe à « absent », et ses nœuds ne jouent plus dans aucun graphe, ancien ou neuf. **En vigueur** : le conducteur dit à la façade chaque graphe de pas qu'il installe, porté ou réessayé (`frame.md` amendement 20 point 186). La façade passe alors à l'hôte la génération de ce graphe (`ModuleHost::graphs_in_force(&mut self, g)`), qui ne fait que monter (`fetch_max`). Si une demande marquée au plus g attend, l'hôte lève le drapeau de travail du tableau. S3, lui, ne lève jamais ce drapeau pour une attente de génération : pas de lot vide en boucle. **Un seul en vol** : la façade ne poste une compilation que si aucun jeu de la piste principale n'est en vol, ni porté, ni gardé par le conducteur. Elle jette tout résultat d'une génération plus vieille que la plus récente qu'elle tient ou que celle en vigueur. **Coût** : deux entiers atomiques ; une comparaison par module qui attend, au lot où la génération monte. Essais : `enable_installs_when_graphs_come_before_the_preparation_ends`, `enable_installs_when_the_preparation_ends_before_the_graphs`, `a_newer_generation_still_installs`, `disable_stops_without_waiting_for_graphs`, `an_older_compilation_never_lowers_the_generation`, `waiting_for_graphs_runs_no_empty_lot` | §3.7 |
| 117 | (B1 (a) à (d) ; **précise** le point 116) **Chaque issue d'un jeu de graphes, qui l'apprend, ce que deviennent les demandes.** (a) **La compilation échoue** : le travail rend l'erreur à la façade, qui appelle `ModuleHost::graphs_refused(&mut self, g, code)`. (b) **La liaison est refusée** : au retour du lot, la façade regarde `bundle.graphs`. Une partie est **liée** quand son champ (`step`, `service`) est vide alors qu'elle était portée ; une partie encore là est refusée. La façade garde ce qui est refusé avec sa génération et le **reporte elle-même** au lot suivant, une fois. Un second refus de la même partie est un échec : `graphs_refused(g, code)`. Une liaison à moitié faite (le pas lié, le service refusé) laisse le pas suivre son cours, et seul le service est reporté. (c) **L'installation est refusée** (`bundle.step_graph_refused`, pas un mode d'autorité) : le conducteur a jeté le graphe ; c'est un échec, `graphs_refused(g, code)`. (d) **Un mode d'autorité réessayé** : le conducteur garde le graphe et le réinstalle à un lot suivant ; la façade l'apprend par le même avis d'installation (`frame.md` amendement 20 point 186) ; rien d'autre n'est en vol d'ici là. **`graphs_refused(g, code)`** : chaque module dont l'allumage est marqué au-dessus de la génération en vigueur et au plus g, et qui attend des graphes, est abandonné (point 61) avec `module.start_failed {module, invocation, code: module.graphs_refused}` ; la génération voulue monte, puisque ces modules sortent du jeu voulu. Un module déjà arrêté n'a rien à défaire. Les échecs ne bouclent pas : une nouvelle génération ne naît que si elle retire au moins un module. Essais : `a_failed_compilation_fails_its_starts`, `a_refused_binding_is_carried_again_once`, `a_refused_installation_fails_its_starts`, `a_retried_authority_graph_comes_in_force_when_installed` | §3.7 |
| 118 | (Mc ; **remplace** dans le point 69 la recette prise par la façade, et **précise** `frame.md` point 183) **La recette se prend au nœud S3, et toute recompilation de la piste principale passe par elle.** S3 bâtit la `GraphRecipe` quand il a la main, à la fois l'hôte et le registre : génération voulue ; systèmes et familles du jeu voulu (des modules installés et non demandés éteints, plus ceux demandés allumés), chacun avec son drapeau de présence ; les deux nœuds des modules ; une cible possédée `OwnedStepTarget { world: WorldId, types: FrozenTypes, authority: AuthorityCheck, settings: OwnedStepSettings }`, où `OwnedStepSettings { index: DeclIndex, counts: Vec<(SettingKey, u32)> }` porte l'index des réglages de build et le nombre de passes lu au registre pour chaque réglage de passes que nomme un système de la recette. Il la remet à la façade par une file sans verrou à une place (point 123). **Ce qui fait bâtir une recette** : la génération voulue au-delà de celle demandée en dernier ; un mode d'autorité attendu (la façade lève le drapeau « recette » du tableau quand `ServiceSource::authority_waits` lui est dit) ; un ensemble changé qui porte un réglage de passes nommé par un système de la recette (S3 le voit par les rangs qu'il prend). **Toujours depuis le jeu voulu**, jamais d'un graphe de pas compilé ailleurs, si bien que S3 et les systèmes des modules ne disparaissent jamais d'une recompilation. **Le crochet de piste** (`TrackHook::validate_graph`) : un travail de fond ne peut pas l'emprunter. La compilation en fond passe `None`, et la façade refuse de poser un crochet sur la piste principale d'un hôte qui a des modules (`frame.hook_needs_owned_check`) jusqu'à ce que `frame-L9` dise une forme possédée du contrôle ; P1 n'en pose aucun avant. **Coût** : à un changement seulement, une copie de l'index et de quelques nombres | §3.7, §4 |
| 119 | (B2, mineur 5 ; **remplace** le point 72 et, au point 46, la signature de `CoreSettingsSink`) **Le socle a un seul chemin, et l'ECS n'y passe pas.** `CoreSettingsSink::sets_changed(&mut self, sets: &[usize], registry: &SettingsRegistry)` : plus de `ServiceContext`, le socle ne touche aucun monde. Les règles de l'ECS (`ecs.*`, dont deux réglages `simulation` de portée `track`) arrivent déjà à chaque monde à l'étape 1c, datées et par piste (`World::apply_settings_delta` puis `apply_rules`) : le sink ne les applique pas. Le nœud `engine.service.world_rules`, sa case par piste et l'emploi de la demande `FACTS` pour lui sont retirés. **Ce que le sink fait au nœud S3** : des écritures de valeurs (journal, mémoire, noms, `Registry::apply_settings`). Ce qui peut créer un fil ou prendre les verrous du plan et de la topologie (`Scheduler::apply`) n'est pas fait dans S3 : le sink dépose les valeurs résolues de `task.*` dans une file sans verrou à une place (point 123), et la façade les applique hors du lot. `core-L7b` dit où, sans attente sur un pas. Essais : `core_settings_take_one_path` (`core-L7b`) ; `ecs_rules_reach_every_world` garde le chemin daté de l'étape 1c (`core-L7b`) | §3.7, §4 |
| 120 | (Md ; **précise** le point 71) **Le pire dépassement de S3, et qui le compte.** L'unité garantie par passage est un `install`, un `stop` ou un `serve` ; ses `settings_changed` et `facts_changed` s'y ajoutent. Le pire est donc la plus longue de ces étapes d'un module présent : ce n'est pas borné par l'hôte, c'est une faute du module. S3 lit l'horloge avant et après chaque unité (il la lit déjà quand il a du travail). Une unité au-delà de sa part est dite au journal (`module.service_overran {module, step, ns}`) et comptée par l'hôte. La frame ne la compte pas (elle ne compte que la fin de S2) ; la phrase « compté par la frame comme tout dépassement » est retirée. Lot : `core-L6`, `crates/t3dd_module/src/host/serve.rs`. Essai : `an_overlong_unit_is_said_and_counted` | §3.7 |
| 121 | (Me, mineur 13 ; **remplace** le compte du point 70) **Ce que paie l'hôte, sans travail de module, en un seul compte.** Le tableau tient **un seul mot de demande** (travail, faits, recette prête, vidage inachevé), lu d'une seule lecture atomique. **Piste principale, à chaque cycle du conducteur où elle est rentrée** : `ServiceSource::pending` lit ce mot, une lecture. **Piste principale, à chaque lot** : nœud S3 = un appel, une conversion de type, la lecture de `settings_missed`, celle du mot, l'échange de deux vecteurs et le test du vide (`take_changed_sets`), la comparaison de la génération des faits, le test de la liste d'attente des fils ; nœud du vidage des modules (s'il y a un module) = un appel et le test de la demande `TRIM`. **Au retour de chaque lot** (`give_back`) : le test d'une `Option` (des graphes portés ou non). **Une autre piste** : rien. **Un hôte sans module** : le compte de la piste principale, sans le vidage des modules. **Mesure d'une unité** (point 120) : seulement quand il y a du travail. **Une demande `TRIM` sans hôte** (une faute de la façade) : le drapeau « vidage inachevé » reste levé et reprend au lot qui porte l'hôte, rien n'est perdu. Essai : `serving_at_rest_allocates_nothing` (`core-L6`), qui le prouve sans allocation ; le repos ne lit aucune horloge : la relecture le vérifie (dans `ModuleHost::serve`, la première lecture suit le retour du repos ; le nœud n'en lit aucune), et le lot `horloge-comptee` (`t3dd_base`) y ajoute le compte par essai | §3.7 |
| 122 | (Mg ; **précise** `commandes.md` amendement 42 point 2 et le point 73) l'attente de `module.enable X` finit sur l'événement **de X** : `module.started` ou `module.start_failed` dont le sujet est X et l'invocation la sienne. Les requis de X s'allument avant lui avec la même invocation, sans finir l'attente. Pour `module.disable X` avec `cascade`, elle finit sur `module.stopped` de X, que l'ordre inverse du tri fait venir en dernier. Les événements `module.*` portent le rang du module comme sujet (`commandes.md` amendement 42 point 3). Essais : `enable_waits_for_the_named_module`, `disable_cascade_waits_for_the_named_module` (`core-L6b`) | §3.7, §9 |
| 123 | (Mf) **Les passages entre fils** : la recette (S3 vers la façade), le résultat d'une compilation (le travail vers la façade) et les valeurs de `task.*` (le sink vers la façade) passent chacun par une `BoundedQueue` de capacité 1 (`t3dd_collections`, sans verrou). La file de la recette et `recipe_back` sont au tableau, réservées à la naissance de l'hôte. `recipe_back` a deux places, une par recette que l'hôte fait (point 236 (a)). Celle du résultat d'une compilation et celle des valeurs `task.*` portent des types de la façade (`CompiledTrackGraphs`, `SchedulerConfig`) : elles sont à la façade, réservées à sa naissance. Le tableau n'en tient que les bits `COMPILED` et `TASK_VALUES` (point 147), que la façade lève et efface par `ModuleBoard::raise` et `take`. Le producteur qui la trouve pleine remplace la valeur : il prend l'ancienne, puis pose la neuve. Une seule valeur est utile, puisqu'un seul jeu est en vol (point 116) et que la dernière valeur de `task.*` l'emporte. Coût : une opération atomique de chaque côté, à un changement seulement | §3.7 |
| 124 | (Mh ; **précise** les points 61, 73 et 104) **Allumer et éteindre qui se croisent.** (1) Une extinction demandée pendant la préparation ou avant l'installation abandonne avec la cause de la demande (point 104). Elle émet `module.start_failed {module, invocation de l'allumage, code: module.start_cancelled}`, puis `module.stopped {module, invocation de l'extinction}` avec « n'avait pas tourné ». (2) Une demande défaite avant S3 (allumer puis éteindre, ou l'inverse) : S3 remet l'octet d'état à la phase réelle et émet `module.start_failed` (`module.start_cancelled`) pour l'allumage défait. La génération voulue monte, puisque l'état voulu se lit sur la demande (point 231) ; le raccourci du point 153 (4) la règle sans rien compiler quand rien n'est en vol (point 227). (3) Un module redemandé allumé pendant que sa préparation tourne encore : aucune seconde préparation n'est postée ; à la réception de l'issue, la demande **de ce moment** décide entre installer et abandonner. (4) Un requis qui échoue : chaque dépendant abandonné émet `module.start_failed` avec `module.requirement_failed`, ce qui finit son attente. Essais : `disable_during_preparation_says_both`, `an_undone_request_restores_the_state`, `a_second_enable_posts_no_second_preparation`, `a_failed_requirement_fails_its_dependents` | §3.7, §9 |
| 125 | (Mk, mineur 11 ; **remplace** `frame.md` point 184 sur l'ordre) **S3 est le premier nœud de la place `BeforeTrim`** : `ServiceTemplate::with_node` range les nœuds de cette place par un rang (`ServicePlace::BeforeTrim(rank: u8)`), S3 au rang 0 et S4 au rang 1, puis dans l'ordre des appels à rang égal. `scene-L4` pose S4 dans le gabarit de service que la façade passe à la recette. S4 n'est pas un nœud de module au sens du contrat (point 65 inchangé) : c'est un nœud de modèle, qui sort sur place quand le module `scene` est éteint (sa présence). Son coût, éteint : un appel par lot de service | §3.8, §4 |
| 126 | (Ml) **Les états de l'hôte se lisent : `module.status`** (classe `observe`, sans argument). Il rend les générations voulue et en vigueur, le jeu en vol (oui ou non, sa génération), le dernier refus de graphes (code, génération), les comptes de `settings_missed`, de `module.host_not_lent` et de `module.service_overran`, et la longueur de la liste d'attente des fils. Les codes `module.host_not_lent`, `module.graphs_refused`, `module.start_cancelled`, `module.requirement_failed`, `module.service_overran`, `module.prepare_interrupted` et `module.handle_revoked` entrent au tableau du §9. Le code `module.installed_before_binding` est retiré (point 116 : plus d'installation sur la foi de graphes portés). Essai : `module_status_reads_the_host` | §9 |
| 127 | (Mi ; **précise** les points qu'ils gardent) **Chaque essai à son point et à son lot** : `core_settings_told_before_the_modules` et `a_set_change_tells_only_its_module` (point 46, `core-L6`) ; `added_service_nodes_take_their_place` (`frame.md` points 142 et 125, `core-L6`) ; `switching_an_admin_module_is_refused_for_now` (point 49, `core-L6`) ; `generated_list_carries_needs_and_initial_state` et `module_without_initial_state_refused` (point 41, `core-L6`, dans `crates/t3dd_project/tests/project/support.rs` et `main.rs`) ; `serving_at_rest_allocates_nothing` (point 121, `core-L6`) ; `enable_answers_when_installed` et `enable_says_pending_past_its_wait` (point 48, `core-L6b`) ; `a_blocked_module_wakes_when_its_fact_comes` (point 43, `core-L6b`) ; `module_change_waits_for_graphs` est **retiré**, remplacé par les essais du point 116 ; l'essai du fichier `changed_set_by_rank.rs` s'appelle `a_changed_set_is_read_by_its_rank` (`reglages.md` amendement 22 point 5). `a_host_without_modules_applies_a_core_setting` reste à `core-L6` (sink d'essai) ; à `core-L7b`, il devient `the_facade_without_modules_applies_a_core_setting` | §12, §14 |
| 128 | (Mj, mineur 9 ; **précise** le point 84) **Fichiers nommés en plus** : `core-L6` touche `crates/t3dd_frame/src/step/mod.rs` (l'export d'`OwnedStepTarget`), `crates/t3dd_frame/src/step/template.rs` (`StepGraph::compile_with`) et `crates/t3dd_frame/src/conductor/service.rs` (l'avis d'installation, `frame.md` amendement 20 point 186). L'exception sur « le fichier de l'état du participant » est retirée (point 108). Les essais de `t3dd_project` sont `crates/t3dd_project/tests/project/support.rs` et `main.rs`. `commandes-L15` : le constructeur est `crates/t3dd_command/src/registry.rs`. `copies-modules` : `crates/t3dd_ecs/src/resource/settings.rs` et `crates/t3dd_settings/src/registry/publish.rs`. **Ordre** : `copies-modules` part après `core-L6b` (tous deux touchent `crates/t3dd_module/src/host/**`) | §14 |
| 129 | (mineurs 4, 7, 10 ; **précise** les points 69, 73 et 78) Le point 69 remplace aussi `ModuleHost::graphs_wanted`, `step_systems()` et `families()` du point 45 : ces lectures passent à la recette (point 118). La préparation d'un module dont la demande est acceptée au S2 d'un lot est postée par le S3 **de ce même lot**. `module.start_failed` porte l'invocation de la demande, ou 0 pour un allumage du lancement ; « demandé par une commande » devient « demandé par une commande ou au lancement » | §3.7, §9 |
| 130 | (mineur 8 ; **précise** le point 75) la copie insérée à l'installation porte les valeurs en vigueur **au prochain pas** du monde et la version de ces valeurs ; une version datée plus loin s'applique ensuite à l'étape 1c. À vérifier et à prouver par `copies-modules` : `a_copy_inserted_at_install_holds_the_next_step_values` | §3.9 |
| 131 | (besoin d'`entrees-L1` : remettre un anneau à `window` ; **ajoute** au contrat) **Une valeur passe d'un module requis à celui qui le requiert : une offre.** **Déclarer** (pur) : `ModuleDeclarations::offers(name)` chez celui qui offre, `ModuleDeclarations::takes(from, name)` chez celui qui prend. La fusion des déclarations refuse au lancement : `from` absent des `requires` du preneur (`module.offer_not_required`) ; `name` jamais offert par `from` (`module.offer_unknown`) ; deux preneurs pour une même offre (`module.offer_taken_twice`). **Offrir** : la préparation de celui qui offre appelle `PrepareContext::offer(name, value: Box<dyn Any + Send>)`. Une offre non déclarée est refusée (`module.offer_undeclared`), une seconde offre du même nom dans la même vie aussi (`module.offer_twice`). **La place** : à chaque vie de celui qui offre, une place par offre faite, `Arc` d'une `BoundedQueue` de capacité 1 (`t3dd_collections`, sans verrou), créée par la préparation (travail de fond). L'hôte la tient dans sa table, une case par offre déclarée, réservée à la déclaration. **Prendre** : la préparation du preneur appelle `PrepareContext::take_offer(from, name) -> Result<OfferLease, EngineError>`. `OfferLease` est un bail : `Send`, pas `Sync`, il ne se clone pas. `value_mut(&mut self) -> &mut (dyn Any + Send)` donne la valeur, que le module convertit une fois (`downcast_mut`) puis garde par référence. Aucun générique dans l'interface. **Rendre** : la destruction du bail remet la valeur dans sa place, où que ce soit (`stop`, abandon, une panique qui se déroule, la fin d'un fil du module). Il n'y a pas d'appel « rendre » à oublier. **Qui possède la valeur, à chaque instant** : (1) la préparation de celui qui offre, jusqu'à `offer` ; (2) le contexte de la préparation, jusqu'à son issue ; (3) la place, tenue par l'hôte, dès que l'hôte reçoit l'issue réussie : au nœud S3, ou au lancement entre deux rangs (point 105) ; (4) le bail, de `take_offer` jusqu'à sa destruction ; (5) de nouveau la place ; (6) à l'arrêt ou à l'abandon de celui qui offre, l'hôte lâche sa place. Si un bail vit encore, il remet sa valeur dans la place orpheline, et la place tombe avec ce bail, valeur comprise (`ArrayQueue` détruit ce qu'elle tient). Rien ne reste après les deux | §3.7, §4 |
| 132 | (suite du point 131) **L'ordre, les arrêts, les échecs, le rallumage, le coût, les essais.** **Ordre** : l'hôte ne poste la préparation d'un preneur que lorsque **chaque offre qu'il prend est dans sa place**. Cela couvre trois cas, sans autre règle. (a) Les deux sont allumés par la même demande : la préparation du preneur part au nœud S3 qui reçoit l'issue de celui qui offre, une période de service plus tard, à un changement seulement. (b) Au lancement : le rang suffit. (c) Le preneur est rallumé et un bail de sa vie d'avant vit encore dans un fil : il attend comme au point 140. Une place vide parce que la vie de celui qui offre n'a rien offert fait échouer le preneur (`module.start_failed`, code `module.offer_absent`). Si le bail n'est pas revenu dans le délai du point 101, le preneur échoue aussi (`module.offer_held`). Un bail détruit lève le drapeau de travail du tableau et réveille le conducteur (la place tient le réveil du tableau, point 59) : pas de lot en boucle. **Arrêts** : celui qui offre ne s'arrête pas sous un preneur allumé. `module.disable` refuse sans `cascade` ; avec, l'ordre inverse des rangs arrête le preneur d'abord. Un échec ou une panique de celui qui offre éteint d'abord ses dépendants (point 137). **Une valeur perdue** (un bail oublié par `mem::forget`) : la place reste « dehors » ; le preneur rallumé échoue avec `module.offer_held`, et le message donne le remède : éteindre celui qui offre avec `cascade`, puis le rallumer. **Coût** : rien sur un pas, rien sur un lot de service. Offrir coûte un `Box` et un `Arc` dans une préparation (travail de fond) ; prendre, un retrait de la file ; rendre, un dépôt, une écriture atomique et un réveil. Celui qui offre, éteint, ne garde rien ; sa case dans la table de l'hôte est vide. Pour `input` et `window` : `input` offre `window_ring` (le `ProducerRing` du producteur `Window`), `window` le prend (`presentation.md` amendement 7 point 1). Lot : `core-L6`, fichiers `crates/t3dd_module/src/offer.rs` (neuf), `src/prepare.rs`, `src/declarations.rs`, `src/host/**`. Essais (`crates/t3dd_module/tests/cases/offers.rs`) : `an_offer_reaches_the_module_that_requires_it`, `an_offer_comes_back_when_its_taker_stops`, `an_offer_comes_back_when_a_thread_holding_it_ends`, `a_taker_restarted_waits_for_its_offer`, `a_panicking_taker_gives_its_offer_back`, `an_offer_dies_with_its_offerer`, `an_offer_from_an_unrequired_module_is_refused`, `an_offer_taken_twice_is_refused` ; `serving_at_rest_allocates_nothing` couvre un hôte qui tient une offre | §3.7, §4, §9, §14 |
| 133 | (bloquant de la seconde relecture de l'hôte ; **remplace** dans le point 117 (b) « une partie encore là est refusée » et **précise** le point 117) **Des graphes rendus avec leur mode d'autorité ne sont pas refusés.** Au retour du lot, la façade lit d'abord `bundle.graphs.authority`. **S'il est posé**, le monde attend son mode : rien n'a été lié. La façade reporte ces graphes tels quels à chaque lot de service de la piste principale, jusqu'à ce qu'ils reviennent liés. Elle ne les compte pas comme refus, ne monte aucune génération et ne fait échouer aucun allumage. Le rythme est celui que le conducteur fixe déjà (`retry_at`, un pas ou une image), sans lot en boucle. Les allumages qui attendent ces graphes finissent `pending` à l'échéance de leur attente. `module.status` dit « mode d'autorité attendu » avec la piste et le nombre de lots. **S'il n'est pas posé**, le point 117 (b) s'applique : une partie encore là est refusée. Un refus passager (`BindingOpen`, `Busy`) compte : deux de suite font échouer les allumages qui attendent. C'est un choix (une seule cause d'échec, un état toujours vrai), et le message de `module.start_failed` dit de redemander l'allumage. **Une recompilation qui échoue sans module en cause** (mode d'autorité, nombre de passes) : `graphs_refused(g, code)` ne trouve aucun allumage à faire échouer. L'hôte le dit au journal (`module.graphs_failed_without_module {generation, cause, code}`, niveau erreur, une fois par génération) et le garde dans `module.status`. Les graphes en vigueur restent. Le mode attendu reste attendu, ce que `module.status` dit, et la recette suivante (tout déclencheur du point 118) le reprend. Rien ne boucle : compiler la même recette donnerait la même faute. Essais : `graphs_back_with_their_mode_are_carried_again_uncounted`, `a_recompilation_failing_without_a_module_is_said` (`core-L6`) | §3.7, §9 |
| 134 | (besoin d'`entrees-L1` : une heure au point de service ; **ajoute** au contrat) **Un module lit l'horloge du moteur là où il en a besoin.** `PrepareContext::clock(&self) -> MonotonicClock` rend une copie de l'horloge que la façade démarre à l'étape 1 et donne à l'ordonnanceur (`GraphCompiler::clock`, `ordonnanceur.md` amendement 30 point 4). Les instants d'un module se comparent donc à ceux de la frame, du journal et des événements. La valeur est `Copy` : le module la garde dans sa valeur préparée, son état de marche ou un de ses fils, et lit `now()` au nœud S3 (`serve`, `settings_changed`), sur un fil ou à l'installation. L'hôte la reçoit à sa naissance et la pose par `PrepareInputs::with_clock(self, clock: MonotonicClock) -> Self`. **Coût** : rien pour un module qui ne la lit pas ; une lecture de l'horloge du système par lecture. `ServiceContext` ne change pas, et le nœud S3 ne lit aucune horloge de plus au repos (point 121). Lot : `core-L6` ; avant `entrees-L2`, qui s'en sert. Essai : `a_module_clock_reads_the_engine_clock` | §3.7, §4 |
| 135 | (M2 de la seconde relecture du contrat ; **précise** le point 91 et `ordonnanceur.md` amendement 30 point 7) **Le `Weak` ne suffit pas : l'arrêt de l'ordonnanceur vide la table des travaux à étapes.** Une préparation en file tient `Arc<Registry>`, dont le lanceur de travaux tient `Arc<Shared>`, qui tient la table où la préparation attend. Ce cycle reste : le registre a besoin de son lanceur, et la préparation de `commands()`. **Il est cassé à l'arrêt** : `Scheduler::stop`, une fois les workers sortis, détruit chaque travail à étapes resté dans la table (`ordonnanceur.md` amendement 30 point 14). Le garde de chaque préparation rend « interrompue » (point 61), et l'hôte la reçoit s'il attend encore. Aucun `unsafe`. Coût : à l'arrêt seulement. Essai : `a_queued_preparation_falls_at_scheduler_stop`, une fois, dans `crates/t3dd_module/tests/cases/host.rs` (mineur m8) | §3.7 |
| 136 | (M3 ; **remplace** au point 88 « Un système de pas ne peut donc tenir ni une poignée ni une boîte : le compilateur le refuse », et **précise** `ordonnanceur.md` amendement 30 point 5) **Ce que le compilateur garantit, et ce qui revient à la relecture.** Le compilateur refuse une poignée ou une boîte **posée directement** : un champ d'une ressource, d'un composant ou d'un événement, le corps d'un système, un `static` sans verrou. Tout ce qui rend partageable une valeur `Send` lui échappe : `Mutex`, `RwLock`, une file entre fils, `OnceLock` d'un verrou, `thread_local!`. Cela relève de la relecture et d'un motif de l'étape `conformity` de `tools/check.sh`, qui signale `ModuleOpener` et `FactOutbox` dans un tel contenant, hors des essais (l'auteur nomme le fichier du motif). Les essais de compilation refusée restent, pour la pose directe. Un essai peut ranger les poignées dans un `static Mutex` (`tests/cases/facts.rs:30`), hors d'un pas, et le manuel le dit. `ServiceRequester` (point 138) est `Sync` à dessein : il ne fait que demander un service | §3.7, §4 |
| 137 | (M4 ; **ajoute** au §3.7) **Une panique du code d'un module au nœud S3 n'éteint que ce module.** L'hôte appelle chaque méthode d'un module au nœud S3 dans `catch_unwind(AssertUnwindSafe(…))` : `install`, `settings_changed`, `facts_changed`, `serve`, `trim` et `stop`. **Panique dans `install`** : la valeur préparée est consommée. L'hôte retire du monde les ressources déjà inscrites dans `StartOutput` (`HeldResource::remove`), puis fait l'abandon du point 61 : révocation (point 92), `close_owned`, faits absents. Il émet `module.start_failed {code: module.panicked}`. **Panique dans une méthode de marche** : le module est détruit **sans** `stop`, et ses champs se détruisent : un bail rend son offre, un fil gardé est prié par `close_owned`. L'hôte retire ses ressources, révoque, appelle `close_owned`, rend ses faits absents et émet `module.stopped {cause: Failure, code: module.panicked}`. **Panique dans `stop`** : le module compte comme arrêté, avec le même code, et la suite de l'arrêt se fait. **Ses dépendants** sont arrêtés d'abord, dans l'ordre inverse des rangs, avec la cause `module.requirement_failed`. Ce qu'une méthode a écrit dans le monde avant de paniquer y reste, et le manuel le dit. Le moteur continue. Sous `panic = "abort"`, le programme s'arrête. **Coût** : sans panique, aucune allocation et aucune écriture, le prix d'un appel par méthode appelée ; rien au repos, puisqu'aucune méthode n'est appelée. Essais : `a_panicking_serve_turns_its_module_off`, `a_panicking_install_fails_the_start`, `a_panicking_module_takes_its_dependents_down` | §3.7, §9 |
| 138 | (M5 ; **remplace** au point 113 « si la commande lève le drapeau de travail du tableau ») **Une commande demande le service de son module par une poignée partageable qui ne fait que cela.** `ModuleOpener::service_requester(&self) -> ServiceRequester` : `Clone + Send + Sync`, fait d'un `Arc` du tableau, de la case du module et de sa vie (point 92). La ressource d'état du module (point 113) peut le tenir. `ServiceRequester::request(&self)` fait sur une vie vivante ce que fait `request_service`. Sur une vie révoquée ou un module éteint, il ne fait rien, sans erreur ni compte. Il n'ouvre rien et ne publie rien. **Coût** : une lecture atomique (la vie), un « ou » atomique (le drapeau du module), un autre (le mot de demande) et un réveil seulement si le mot n'était pas levé ; permis partout, pas compris. `gpu.adapter.reread` et les commandes d'action de `gpu-L1` passent par là (`gpu.md` amendement 8 ligne 45). Essai : `a_command_requests_its_module_service` | §3.7, §4 |
| 139 | (M6 ; **précise** les points 93 et 110) **Une demande de service n'est jamais perdue.** Le nœud S3 n'efface le drapeau de service d'un module qu'à deux moments : juste avant d'appeler `serve` (module en marche), ou en postant de nouveau sa préparation (module bloqué). Un drapeau levé pendant une préparation reste levé. Une préparation qui rend « bloqué » avec le drapeau levé est postée de nouveau au lot suivant. Une préparation qui réussit fait installer, puis `serve` dans le même passage. **Une préparation postée de nouveau reçoit des copies neuves** : faits, réglages et heure, prises quand elle est postée, comme toute préparation. `request_service` d'une poignée révoquée ne fait rien : la poignée refuse ses ouvertures (`module.handle_revoked`), et une demande de service n'est pas une ouverture. Essai : `a_request_during_preparation_is_not_lost` | §3.7 |
| 140 | (M7 ; **remplace** au point 100 « La préparation d'un rallumage le lit ; tant qu'il n'est pas nul, elle cède (`should_yield`) et relit ») **L'hôte retarde la préparation d'un rallumage, et la préparation n'attend rien.** L'hôte ne poste la préparation d'un module rallumé qu'une fois finis les fils de ses vies d'avant. Il le lit dans la liste d'attente du point 101, qui tient déjà tout fil vivant d'un module arrêté : des lectures atomiques (`ThreadWatch::is_finished`), sans verrou. Il attend aussi que les offres qu'il prend soient revenues (point 132). Au-delà du délai du point 101, le rallumage échoue (`module.start_failed`, code `module.earlier_thread_alive`). Tant qu'un rallumage attend un fil, l'hôte garde levé le drapeau de travail du tableau : un lot de service par période, borné par ce délai, et seulement pendant un rallumage qui croise son ancien fil. C'est une exception dite à « pas de lot en boucle » (point 116), parce que la fin d'un fil ne réveille personne. `earlier_threads_alive` reste une lecture. Essai : `a_restart_sees_the_earlier_thread_end` (inchangé), plus `a_restart_past_its_delay_fails` | §3.7 |
| 141 | (M8 ; **précise** le point 95) **Le nom exact l'emporte sur la famille.** `known_fact` cherche d'abord une ligne de nom exact, puis la famille au plus long préfixe. `platform.a11y.screen_reader` (fournisseur `window`) n'est donc pas attribué à la famille `platform.a11y.*` de la façade (`reglages.md` amendement 22 point 7). Lot : `core-L6`, exception déjà ouverte sur `crates/t3dd_settings/src/fact.rs`. Essai : `an_exact_fact_wins_over_its_family` | §3.6, §4 |
| 142 | (M10 de la seconde relecture du contrat, majeur 8 et mineur 6 de la seconde relecture de l'hôte ; **remplace** les points 87, 97 et 109, et l'entrée `enlist_priming` du bloc ; `ordonnanceur.md` amendement 30 point 15) **L'inscription d'amorçage se fait sur deux contextes qui ne sortent pas de leur appel.** `PrepareContext::enlist_priming(&mut self, kind: &'static PrimingKind, payload: TaskPayload) -> Result<Priming, TaskError>` et `DedicatedContext::enlist_priming(&self, kind, payload) -> Result<Priming, TaskError>`. Le premier n'existe que pendant `prepare`, un travail de fond ; le second n'existe que dans le corps d'un fil dédié, qui le reçoit par référence et ne peut pas le cloner. Aucun des deux ne peut être gardé ni atteint depuis le nœud S3 ou un pas : un `&mut` emprunté pour un appel, ou une référence au corps d'un fil, ne survit pas à `'static`. **Le compilateur tient la règle de l'amendement 31 point 17**, sans coût et sans refus à l'exécution. `ModuleOpener::enlist_priming` et `PrimingEnlister` n'existent pas. `task.priming_in_lot` et `task.priming_outside_preparation` ne sont pas écrits. Il n'y a ni marque de vie « installée », ni lecture par inscription. L'inscription d'un fil remplit `PrimingSpec::module` depuis le propriétaire du fil (point 94) ; celle d'un fil sans module n'a pas de module et tombe à l'arrêt de l'ordonnanceur. Le point 54 se lit `ctx.enlist_priming(…)`. Lot : `modules-amorcage`, fichiers `crates/t3dd_module/src/prepare.rs` (la méthode) ; exceptions `crates/t3dd_tasks/src/threads.rs` (`DedicatedContext::enlist_priming`) et `crates/t3dd_tasks/src/opener.rs`. Essais : `a_priming_enlisted_by_the_preparation_falls_with_its_module`, `a_module_thread_enlists_a_priming`, plus les essais de compilation refusée `priming_context_cannot_be_kept` et `dedicated_context_cannot_leave_its_body` | §3.7, §3.11, §4, §14 |
| 143 | (mineurs m3, m4, m5, m10, m11 du contrat ; **précise** les points 92, 101, 105 et le bloc) (m3) `OwnedReport::threads_asked` reste : le journal de l'arrêt dit combien de fils l'hôte a priés, sans compte au §9. `ModuleOpener::module(&self) -> ModuleName`, déjà codé, entre au bloc. (m4) Point 92, le coût : deux lectures atomiques par ouverture (avant et après), une par publication. (m5) `close_owned(&self, owner: TaskOwner, report)` : on ferme une vie, pas un nom. Les fils des vies d'avant sont déjà dans la liste d'attente et ne sont ni repris ni comptés deux fois. Les minuteries se ferment toujours par le module, puisque celles d'une vie passée ont été désarmées. (m10) Point 92 (4) : l'hôte rend absents les faits du module sans passer par la boîte révoquée. Il pose leurs valeurs « absent » dans sa propre liste, une case par nom fourni (réservée à la déclaration), que la façade applique au registre à son relevé des boîtes. (m11) `ModuleHost::prepare_all(&mut self, …, between_ranks: &mut dyn FnMut(&ModuleBoard))` remplace la forme que décrivent les points 42 et 68 | §3.7, §4 |
| 144 | (mineur m6 du contrat ; **précise** le point 101 (b)) Le délai de `stop_wait` se lit sur la valeur **en vigueur pour la vie qui s'arrête**, celle du module installé ou de son dernier `settings_changed`, jamais une valeur qui attend un rechargement. La fusion des déclarations refuse un `stop_wait` qui nomme un réglage absent des ensembles du module, ou qui n'est pas en millisecondes (`module.stop_wait_unknown`). Essai : `a_stop_wait_on_an_unknown_setting_is_refused` | §3.7, §9 |
| 145 | (besoin de `gpu-L1` resté ouvert : la capacité `gpu` absente quand `gpu.headless = none` ; **précise** le §3.7, « annoncer les capacités de l'hôte ») **Un module dit les capacités qu'il donne, et peut en retenir une pour une vie.** `ModuleDeclarations::capability(&mut self, name: &'static str)` déclare une capacité que le module donne quand il est installé. `StartOutput::withhold_capability(&mut self, name: &'static str)` la retient pour cette vie, et une capacité non déclarée est refusée (`module.capability_unknown`). `gpu` la retient quand `gpu.headless = none`, lu dans sa copie : aucun appareil n'est ouvert, et toute commande qui exige `gpu` rend `unsupported_in_mode` (`gpu.md` §3.20). La façade recompose l'ensemble des capacités au nœud S3, à une installation ou un arrêt seulement : celles du type d'hôte, plus celles des modules installés, moins celles qu'ils retiennent. **Coût** : rien par image ni par lot au repos. Lots : `core-L6` (la déclaration et `StartOutput`), `core-L7b` (l'ensemble de la façade), `gpu-L1` (son emploi). Essai : `a_withheld_capability_is_absent` | §3.7, §4, §9 |
| 146 | (majeur 1 de la seconde relecture de l'hôte ; **remplace** au point 45 « Au démarrage, la façade compile les graphes de la génération 1 après `prepare_all`, et le premier lot les porte avec `install_all` ») **Le démarrage suit la règle du point 116.** Les allumages du lancement sont marqués génération 1. La façade compile la génération 1 après `prepare_all`. Si la piste principale naît avec ces graphes liés (`ServiceTemplate::bound`, à l'ajout, hors d'un lot), la façade appelle `graphs_in_force(1)` dès l'ajout réussi. Sinon les graphes suivent le chemin ordinaire : portés, installés, avis du point h1 (`frame.md` point 186). `install_all` n'est plus un geste à part : le nœud S3 installe les modules du lancement au premier lot de service où la génération en vigueur atteint 1. D'ici là, les nœuds des modules sont « absents », et un pas joué avant ne joue aucun système de module. Essai : `launch_installs_once_generation_one_is_in_force` (`core-L7b`) | §3.7 |
| 147 | (majeur 2 ; **précise** les points 121 et 123) **Le mot de demande porte six bits** : travail, faits, recette prête, vidage inachevé, **compilation prête** (levé par le travail de fond après avoir posé son résultat) et **valeurs `task.*` prêtes** (levé par le sink après avoir posé ses valeurs). La façade efface un bit **avant** de vider sa file, donc rien ne se perd. Le compte du point 121 tient : une lecture atomique par cycle du conducteur. Chaque producteur paie un « ou » atomique à un changement seulement | §3.7 |
| 148 | (majeur 3 ; **remplace** dans le point 118 la forme de `OwnedStepTarget` et « une copie de l'index et de quelques nombres ») **La recette ne copie ni l'index ni les types, et le nœud S3 n'alloue pas pour elle.** L'hôte naît avant le gel, que ses déclarations nourrissent. Il reçoit un `Arc<DeclIndex>` et un `Arc<FrozenTypes>`, une copie chacun faite une fois après le gel, par la cible de `launch_recipe`, et les garde pour toute recette suivante (`types_changed` remplace les types). `OwnedStepTarget { world, types: Arc<FrozenTypes>, authority, settings: OwnedStepSettings }` avec `OwnedStepSettings { index: Arc<DeclIndex>, counts: Vec<(SettingKey, u32)> }`. **Deux recettes** sont réservées à la naissance de l'hôte, aux tailles connues par les déclarations (systèmes, familles, réglages de passes nommés). La façade rend la recette compilée par une quatrième file à deux places, une par recette que l'hôte fait (`recipe_back`, points 123 et 236 (a)), et le nœud S3 la vide puis la remplit. **Coût** : deux incrémentations atomiques et un remplissage proportionnel au nombre de systèmes, à un changement seulement. C'est une unité de S3, mesurée comme les autres (`module.service_overran {step: recipe}`, point 120). Essai : `building_a_recipe_allocates_nothing` | §3.7, §4 |
| 149 | (majeur 4 ; **précise** le point 119) **Les valeurs `task.*` s'appliquent sur un travail de fond, jamais dans le cycle du conducteur.** Quand le bit du point 147 est levé, la façade poste une tâche bloquante, au plus une en vol. La tâche vide la file et appelle `SchedulerControl::apply(config, topology)` (`ordonnanceur.md` amendement 30 point 17). Dans un hôte qui a des pistes, cette même tâche refait la relecture de la topologie de `core-L7a` (`service_only/mod.rs`, `put_changes_in_force` pour sa part ordonnanceur). `core-L7b` met cette part dans une fonction que la boucle sans piste et cette tâche appellent toutes deux. Coût : rien au repos ; à un changement, la tâche | §3.7 |
| 150 | (majeur 5 ; **précise** le point 122 ; `commandes.md` amendement 42 point 4) Le sujet d'un événement `module.*` est le **premier mot du contenu** (`payload[0]`, le rang du module). L'attente `WaitOn::Ending` s'abonne à `done` et à `failed` pendant sa durée, de sorte que `emit` écrit ces événements | §3.7, §9 |
| 151 | (majeur 6 ; **précise** le point 124 (2)) **Chaque demande défaite finit son attente.** (a) Allumer, puis éteindre avant S3, le module éteint : l'allumage reçoit `module.start_failed {code: module.start_cancelled}`, l'extinction `module.stopped {invocation: la sienne}` avec « n'avait pas tourné ». (b) Éteindre, puis allumer avant S3, le module en marche : l'extinction reçoit `module.stop_cancelled {module, invocation, code: module.stop_cancelled}`, sujet neuf, son sujet `failed` (`commandes.md` amendement 42 point 4) ; l'allumage reçoit `module.started {invocation: la sienne}` avec « était en marche ». La génération voulue monte, et le raccourci du point 153 (4) la règle sans rien compiler (points 227 et 231) | §3.7, §9 |
| 152 | (majeur 7 ; **précise** le point 128) `core-L6` touche aussi `crates/t3dd_frame/src/conductor/cycle.rs`, pour les deux appels de `step_graph_installed` (`frame.md` point 186) et rien d'autre. **Règle de fusion** : `frame-L3b` fusionne d'abord. Ensuite, entre `core-L6`, `frame-L6a` et `frame-L6b`, celui qui fusionne en second reprend `develop` et garde les lignes de l'autre ; ses lignes se limitent à ce que son exception nomme | §14 |
| 153 | (mineurs 1, 2, 4, 7 de la seconde relecture de l'hôte) (1) Point 125 : S4 tient une copie de la présence de `scene` (l'`Arc<AtomicBool>` du module, donnée par la façade quand elle pose le nœud) et sort sur place quand elle lit « absent » : une lecture atomique par lot. (2) Point 127 : « `frame.md` points 142 et 125 » devient « `frame.md` points 142 et 188 ». (4) Point 116 : quand le jeu voulu est égal au jeu en vigueur (une demande défaite) **et qu'aucune recette plus neuve n'est en vol** (une recette est en vol quand elle est bâtie et n'est ni entrée en vigueur ni refusée ; amendement 25 point 238), le nœud S3 ne bâtit pas de recette et monte la génération en vigueur jusqu'à la voulue (`fetch_max`). Cela coûte la comparaison de deux ensembles de bits, à un changement seulement. Essai : `an_undone_request_compiles_nothing`. (7) Point 120 : « un `serve` » est un appel de `RunningModule::serve` | §3.7, §12 |
| 154 | (M9 ; **précise** les lignes du plan) les lignes `core-L6`, `core-L6b`, `core-L7b`, `modules-amorcage`, `tasks-amorcage`, `tasks-travaux-panique`, `gpu-L1`, `entrees-L1`, `entrees-L2` et `fenetre-L1` du plan sont accordées dans `docs/plan/P1-lots.md` et `docs/plan/P2-lots.md` | §14 |
| 155 | **Le bloc du point 107 est remplacé par le bloc du point 155** (esquisse de signatures, aucun corps), à la fin de cet amendement | §4 |
| 156 | (majeur 1 de la troisième relecture ; **précise** les points 118 et 146) **La recette de la génération 1 se bâtit hors du nœud des modules, au lancement seulement.** `ModuleHost::launch_recipe(&mut self, target: OwnedStepTarget, set_count: usize) -> Result<GraphRecipe, EngineError>` est appelé par la façade après `prepare_all`, avant tout lot, sur son fil, l'hôte n'étant pas prêté. Il bâtit la recette du jeu voulu (génération 1) par la même fonction que le nœud S3, dans la première des deux recettes réservées (point 148). La cible vient de la façade : le monde principal, `Arc<FrozenTypes>`, le mode d'autorité de départ, et `OwnedStepSettings` avec les nombres de passes lus au registre. Après un premier prêt de l'hôte, l'appel est refusé (`module.launch_recipe_late`, code neuf au §9) : toute recette suivante vient du nœud S3. La recette compilée revient par `recipe_back`, comme les autres. Coût : au lancement seulement. Essai : `the_launch_recipe_is_generation_one` (`core-L6` pour la méthode, `core-L7b` pour son appel) | §3.7, §4 |
| 157 | (mineur 3 ; **précise** le point 148) `GraphRecipe::compile(&self, compiler: &GraphCompiler, step: StepTemplate, service: ServiceTemplate, hook: Option<(TrackId, &mut dyn TrackHook)>) -> Result<CompiledTrackGraphs, FrameError>` (bloc du point 155) **emprunte** la recette, qui ne se consomme plus. La façade peut ainsi la rendre par `recipe_back` une fois le résultat posé | §4 |
| 158 | (mineur 4 ; **précise** le point 148) **Un monde principal qui change ses clés donne ses types neufs à l'hôte.** Celui qui appelle `World::rekey` sur le monde principal (la façade) passe le nouvel `Arc<FrozenTypes>` par `ModuleHost::types_changed(&mut self, types: Arc<FrozenTypes>)`, avant le lot qui suit. L'hôte lève le drapeau « recette » : une recompilation est due de toute façon, puisque les graphes liés aux anciennes clés seraient refusés (`ecs.types_changed`). Coût : à un changement de clés seulement. Essai : `a_rekeyed_world_gets_a_recipe_with_its_new_types` (`core-L7b`). **Non vérifié** : qui, dans la façade, appelle `World::rekey` ; l'auteur de `core-L7b` le nomme | §3.7, §4 |
| 159 | (mineur 8 ; **précise** le point 145) **L'ensemble des capacités est un mot atomique du registre.** `ModuleDeclarations::capability(name)` n'admet qu'un nom de `Capabilities::NAMES` (`t3dd_command`) ; sinon le refus est `module.capability_unknown`. Le registre tient les capacités en vigueur dans un `AtomicU16`, au lieu du champ figé : `Registry::set_capabilities(&self, Capabilities)`. Le nœud S3 y écrit l'ensemble recomposé, à une installation ou un arrêt seulement. La porte le lit par une lecture atomique, et seulement pour une commande qui exige une capacité (`requires` non vide) ; une autre commande ne paie rien. Le registre se construit avec les capacités du type d'hôte, puis S3 recompose. Lot : `commandes-L15` (le mot, `set_capabilities`, la porte) ; `core-L6` (l'écriture par S3). **Remplace, dans le bloc du point 155**, le commentaire de `capability` par `// one of Capabilities::NAMES; given while installed` | §3.7, §4 |
| 160 | (**précise** le point 145 et `gpu.md` amendement 8 ligne 45 (a)) Avec `gpu.headless = none`, le module `gpu` **s'installe** sans ouvrir d'appareil et retient la capacité `gpu`. Il n'est **jamais bloqué** pour cela : `module.blocked` reste réservé au cas « aucun adaptateur au plancher » | §3.7 |
| 161 | (**remplace** au point 96 « La ligne `gpu.*` de `KNOWN_FACTS` (fournisseur `gpu`) est écrite par `gpu-L1` ») **Une ligne de `KNOWN_FACTS` par fait `gpu.*`**, chacune avec son nom exact, son fournisseur `gpu` et son sens. `gpu.memory.budget_bytes` est le seul `MoreIsMore` (`gpu.md` amendement 10 ligne 26). Il n'y a pas de ligne de famille `gpu.*`. Le nom exact l'emporte sur une famille (point 141). La fusion des déclarations admet `ModuleDeclarations::fact("gpu.*")` quand toutes les lignes sous ce préfixe ont le même fournisseur que le module, et qu'il y en a au moins une. Écrit par `gpu-L1`. Essai : `a_family_declared_over_exact_lines_is_admitted` (`core-L6`) | §3.6, §14 |
| 162 | (majeur 3 ; **précise** le point 149 et `ordonnanceur.md` amendement 30 point 17) **Aucune application de `task.*` pendant l'arrêt.** (1) La façade cesse de poster cette tâche dès que son arrêt commence, et attend la tâche en vol avant de fermer le conducteur, donc avant `Scheduler::stop`. (2) `SchedulerControl::apply` lit `shared.stopping`, que le lanceur des travaux lit déjà, et rend `task.stopping` s'il est levé : un clone de la poignée gardé ailleurs ne crée aucun worker. Coût : une lecture atomique par application, à un changement seulement ; à l'arrêt, l'attente d'une tâche au plus. Rien par image. Essai : `task_settings_never_apply_during_stop` (`core-L7b`) | §3.7, §3.15 |
| 163 | (mineur 5 ; **précise** le point 133) Quand la recompilation d'un mode d'autorité échoue, **la piste garde son ancien mode** et ses graphes en vigueur, et continue de jouer. Aucun graphe ne revient avec un mode, donc le conducteur n'attend rien. Le mode demandé reste noté « attendu, compilation refusée » dans `module.status`, avec le code. La façon d'en sortir est de redemander le mode, ou de faire tout autre changement qui bâtit une recette (point 118) : le journal le dit dans son message | §3.7 |
| 164 | (mineur 6 ; **précise** le point 140) **Le coût d'un rallumage qui attend son ancien fil** : au plus (délai du point 101 ÷ période de service) lots de la piste principale. Chacun coûte ce que dit le point 121, plus une lecture `is_finished` par fil attendu. Il n'est payé que pendant ce rallumage. Aucun chiffre n'est publié avant sa mesure, à `bench/` avec le lot de service | §3.7 |
| 165 | (mineur 7 ; **remplace** au point 138 « permis partout, pas compris ») `ServiceRequester::request` est permis partout, **y compris dans un pas**. Le « ou » du mot de demande dit si le mot était déjà levé. Dans ce cas, aucun réveil. Sinon, un réveil du conducteur, qui peut être un appel au système : **au plus un par période de service**, puisque le mot reste levé jusqu'au lot qui le traite | §3.7 |
| 166 | (mineur 10 ; **précise** le point 135 et `ordonnanceur.md` amendement 30 point 14) `Scheduler::stop`, une fois les workers sortis, détruit aussi **toute tâche restée en file** (tâches fixes, voies) et **la charge de chaque minuterie encore armée**, pas seulement les travaux à étapes. Tout `Arc<Registry>` qu'elles tiennent tombe. Coût : à l'arrêt seulement. Essai : `nothing_queued_outlives_scheduler_stop` (`core-L6`). **Non vérifié en entier** : la liste des files de l'ordonnanceur ; l'auteur la dresse dans `participant/scheduler.rs` | §3.7 |
| 167 | (majeur 2 ; **précise** le point 136) Le motif de conformité qui signale `ModuleOpener` ou `FactOutbox` dans un contenant partageable s'écrit dans `tools/conformity/src/sections/clean_code.rs`. Seules ses lignes, par exception de `core-L6`. Règle de fusion avec les lots qui tiennent `tools/conformity` (`levee-tooling`, `core-LT6`) : celui qui fusionne en second reprend `develop` et garde les lignes de l'autre | §14 |
| 168 | (relecture des points 156 à 167, un écart neuf ; **remplace** la signature du point 157) `GraphRecipe::compile(&self, compiler: &GraphCompiler, step: StepTemplate, service: ServiceTemplate, hook: Option<(TrackId, &mut dyn TrackHook)>)` : la recette reste **empruntée** (elle ne se consomme pas, la façade la rend par `recipe_back`), et **les gabarits de pas et de service lui sont donnés à chaque compilation** par celui qui appelle. Leurs nœuds en boîte ne se copient pas : une recette seulement empruntée ne peut pas les garder d'une compilation à la suivante ; et le nœud S4 de la scène reste posé dans le gabarit de service passé à la recette (point 125). Coût : celui d'une compilation de graphes, jamais dans une image | §4 |
| 169 | (relecture des points 156 à 167, mineur ; **précise** le point 159) Le champ public `HostFacts::capabilities` reste tel qu'il est : c'est la **valeur de départ** des capacités, celles du type d'hôte, que le registre prend à sa construction. Le mot atomique est interne au registre ; aucun des fichiers qui construisent `HostFacts` ne change | §3.7, §4 |
| 170 | (arrêt 1 ; **précise** les points 92 et 143) **Une ouverture d'une poignée révoquée refuse sous son propre nom.** `TaskError` gagne la variante `OwnerRevoked`, code `task.owner_revoked` (« the life of the module that holds this handle has ended »), ajoutée à la liste fermée du §4 d'`ordonnanceur.md` (amendement 30 point 21). `ModuleOpener` lit la vie avant d'ouvrir : si elle est révoquée, il rend `OwnerRevoked`. Il relit la vie **après** avoir ouvert : si elle a été révoquée entre-temps, il prie le fil qu'il vient de lancer, ou désarme la minuterie, ou ferme la voie, puis rend `OwnerRevoked`. `FactOutbox::publish` garde `module.handle_revoked` (un `EngineError`). **Coût** : les deux lectures atomiques que compte déjà le point 143, et rien de plus pour une ouverture ordinaire. Lot : `core-L6`, temps de l'hôte, exception `crates/t3dd_tasks/src/participant/error.rs` (la variante et son code). Essais : `opener_refused_after_stop`, `an_opening_racing_the_stop_is_closed` | §3.7, §4 |
| 171 | (arrêt 2 ; **précise** le point 166) seules les tâches à corps en boîte (`TaskPool::boxes`) peuvent retenir un `Arc<Registry>` ; voies et minuteries ne portent que des mots. `Scheduler::stop` les détruit par `drop_left` dans `fixed.rs`, appelé dans `stop_workers` comme celui de `job.rs`. Lot : `core-L6`, temps de l'hôte, exception `crates/t3dd_tasks/src/fixed.rs` (cette seule fonction). Essai : `nothing_queued_outlives_scheduler_stop` | §3.7 |
| 172 | (arrêt 3 ; **précise** le point 144) l'unité de `stop_wait` se vérifie **à la façade**, au gel. Elle tient le registre des types, où vit l'unité. Un réglage qui n'est pas en millisecondes est refusé avec le même code, `module.stop_wait_unknown`. `t3dd_module` ne refuse que le réglage absent des ensembles du module, ce qui est écrit. Lot : `core-L7b`. Essai : `a_stop_wait_not_in_milliseconds_is_refused` | §3.7 |
| 173 | (arrêt 4 ; **précise** le point 112) un code déjà pris **entre deux modules** est refusé par la fusion des déclarations, ce qui est écrit. Un code déjà pris **par le socle** est refusé par la façade au gel, contre la liste des codes du registre des commandes (`error.*`), avec le même message, qui nomme les deux. Lot : `core-L7b`. Essai : `a_module_code_taken_by_the_socle_is_refused` | §3.7 |
| 174 | (arrêt 5 ; **précise** le point 110) **Un événement ne porte que des nombres.** `module.blocked` porte le rang du module en `payload[0]` (le sujet, point 150) et les 64 premiers bits de l'empreinte du nom de la capacité en `payload[1]`. La raison, le module et la capacité en clair vont au journal, avec l'invocation. `module.status` rend, pour un module bloqué, le nom de la capacité avec son empreinte, si bien qu'un client relie les deux sans lire le journal. `module.unblocked` porte le rang seul | §3.7, §9 |
| 175 | (arrêt 6 ; **précise** le bloc du point 155) **Le design suit le code** pour chaque écart nommé ; aucun ne revient au bloc. (a) Le lecteur des codes est `codes()`, puisque Rust refuse deux méthodes du même nom. (b) Les jeux de clés se lisent par `keyed_sets() -> &[DeclaredKeys]`, avec `pub struct DeclaredKeys { pub name: &'static str, pub keys: Vec<DeclaredKey> }`. (c) `ThreadWatch::name()` rend le nom statique du `DedicatedSpec`, sans index ; le nom avec index est celui de `task.thread.list` (point 103). (d) Ces lectures, propres à l'hôte, restent hors du contrat d'un module : `ModuleHost::capabilities(&self, into: &mut Vec<&'static str>)` (la façade, au lancement, point 169), `ServeReport::served`, `StartOutput::withheld()`, `TaskOpener::spawn_dedicated_indexed_for` et `TaskOpener::threads_alive` (`ordonnanceur.md` amendement 30 point 8), et `FactMembers`. (e) `LeftOver` perd `threads_not_asked`, comme le veut le point 101 (a). (f) `OwnedReport::still_running` reste : au temps de l'hôte, c'est par lui que l'hôte remplit la liste d'attente des fils (point 101 (a)) | §4 |
| 176 | (arrêts 6 et 7 de l'auteur) **Ce qui revient au temps de l'hôte de `core-L6`**, et non à un autre lot : `task.thread.list` avec le module, la vie et l'index (`diagnostics.rs`, la sortie de `thread_list`, exceptions déjà au plan) ; le passage du catalogue à `t3dd.modules.v2` (`reglages.md` amendement 22 point 3), puis son message de refus (`reglages.md` point 9) ; `serving_at_rest_allocates_nothing` avec un hôte qui tient une offre. `core-L6b` et `core-L7b` ne changent pas pour eux | §14 |
| 177 | (`presentation.md` amendement 8 point 20 ; **précise** les points 131 et 132) **L'hôte offre aussi des valeurs, que le programme de l'hôte lui donne au lancement.** `HostLaunch` gagne `pub host_offers: Vec<(&'static str, Box<dyn Any + Send>)>`, vide par défaut. Un hôte de console y met `("input.producer_makers", Box::new(makers))`, avec `makers: Vec<Box<dyn InputProducerMaker>>` (type de `t3dd_input`), comme la façade donne `WindowBackend` à `WindowPump`. Un module le déclare par `ModuleDeclarations::takes_from_host(name)` et le prend dans sa préparation par `PrepareContext::take_host_offer(name) -> Result<OfferLease, EngineError>`. C'est le même bail : il revient dans sa place à l'arrêt du module, et un rallumage le reprend. **Une offre que le programme n'a pas donnée** rend `module.offer_absent` sans faire échouer le module ; `input` lit alors une liste vide. Celui qui offre est l'hôte, qui vit autant que le moteur : sa place ne tombe qu'à l'arrêt. La borne de 251 fabricants est celle d'`input`, qui la vérifie. **Coût** : rien sur un pas ni sur un lot ; hors d'une console, rien du tout. Lots : `core-L6b` (l'hôte et le contrat), `core-L7b` (`HostLaunch`). Aucun lot de la fenêtre n'en dépend. Essais : `a_host_offer_reaches_its_module`, `a_missing_host_offer_is_absent_not_a_failure` | §3.7, §4 |
| 178 | (M2 ; **précise** les points 101 (a) et 140, et l'amendement 30 point 8 d'`ordonnanceur.md`) **`close_owned` rend une surveillance de chaque fil vivant de la vie** : celui déjà prié par le module, et celui qu'il prie lui-même. Tous vont dans `still_running`. `threads_asked` reste le compte de ceux qu'il a priés. **Sans allocation** : `still_running` est le vecteur de l'appelant, que l'hôte garde d'un arrêt à l'autre. L'hôte le réserve à sa naissance à la capacité de `task.max_dedicated_threads` résolu, puisqu'une vie ne peut pas tenir plus de fils. Un arrêt se fait au nœud S3, jamais dans un pas. La doc d'`OwnedReport` dit la règle du point 101. Lot : `core-L6`, temps du contrat, exception déjà ouverte sur `crates/t3dd_tasks/src/threads.rs` et `src/opener.rs`. Essai : `close_owned_watches_every_living_thread` (un fil oublié par son module est surveillé et compté) | §3.7, §4 |
| 179 | (M3 ; **précise** le point 159) le nom d'une capacité déclarée se compare à `Capabilities::NAMES` **à la fusion des déclarations** (`check_names`, au lancement). Un nom inconnu y est refusé avec `module.capability_unknown`, qui nomme le module et le nom. La vérification de `withhold_capability` à l'installation reste, avec le même code. Essai : `an_unknown_capability_is_refused_at_launch` (`core-L6`, temps du contrat) | §3.7 |
| 180 | (m1 ; **précise** le point 175 et la règle 07) **Aucun `impl Trait` dans une signature publique entre crates.** Une lecture rend une tranche (`&[T]`) quand ses données sont rangées d'un seul tenant. Sinon, elle rend un itérateur concret, nommé et exporté, comme `FactMembers`. `ModuleDeclarations::codes() -> &[&'static ErrorCode]` ; `keyed_sets() -> &[DeclaredKeys]` ; `ModuleHost::declarations()` et `ModuleBoard::names()` suivent la même règle, et l'auteur choisit la forme selon leur rangement. Coût : aucun, ce sont les mêmes données | §4 |
| 181 | (m2, m3 ; **remplace** au point 134 `PrepareInputs::with_clock`) `scratch` rend `&TaskScratch<'a>`, comme le code. **L'horloge est toujours donnée, sans repli** : elle entre au constructeur, `PrepareInputs::new(commands, facts, clock)`. `with_clock` et le repli sur l'horloge du travail sont retirés. Il n'y a plus d'oubli possible, ni de code mort | §4 |
| 182 | (« ce qui est à écrire », point 59 ; **retire** du point 59 le refus « un fait déclaré par deux modules » et le code `module.fact_owned_twice`) Ce refus ne peut pas arriver : chaque ligne de `KNOWN_FACTS` a un seul fournisseur, et un fait déclaré par un autre module est déjà refusé par `module.fact_not_its_own`, famille comprise (point 161). Le code est retiré du §9 et de `codes::ALL` | §3.7, §9 |
| 183 | (M4 ; **précise** les points 57 et 66) **Le design suit les noms de l'auteur** : `initial_state_reads_by_profile` remplace `initial_state_follows_the_profile` ; `opener_kept_after_prepare_opens_a_thread_later` est fusionné dans `opening_at_the_service_node_is_allowed`. **Sont du temps du contrat de `core-L6`**, à écrire avant son second temps, parce qu'ils ne dépendent pas de l'hôte : `prepare_context_gives_no_task_context` (compilation refusée), `memory_account_twice_gives_the_same`, `nothing_published_costs_one_load` (au repos, une lecture de `facts_pending`), `a_fact_published_reaches_the_registry` (jusqu'à `ModuleBoard::take_facts`), `a_forgotten_timer_is_disarmed_and_counted` | §12 |
| 184 | (m6, m7 et la note pour l'hôte ; **précise** les points 92 et 139) (a) **Le plafond du numéro de vie** : un allumage qui atteindrait `u32::MAX` est refusé (`module.start_failed`, code neuf `module.lives_exhausted`). Un numéro n'est jamais réemployé, et une poignée révoquée ne revit jamais. On ne l'atteint pas en pratique, mais la règle est écrite. Coût : une comparaison par allumage. (b) **Le drapeau de service est effacé à la fin d'une vie**, par l'hôte, dans `end_life`, juste après la révocation : une demande de la vie morte ne donne pas de `serve` à la suivante. Coût : une écriture atomique par arrêt, rien au repos. Cela s'ajoute aux deux moments du point 139. (c) **Une préparation qui finit réveille le conducteur** : `Outcomes::give` passe par le réveil du tableau (point 59, le `WakeHandle` que la façade pose par `set_wake`). Il lève le mot de travail par un « ou », et ne réveille que si le mot était baissé, comme `request_service`. Ainsi, une piste endormie fait son lot de service au lieu d'attendre un autre réveil. Coût : un « ou » atomique et au plus un réveil par issue de préparation, à un changement seulement. Essais : `a_life_number_is_never_reused`, `a_request_of_a_dead_life_serves_nothing`, `a_preparation_ending_wakes_a_sleeping_track` (ce dernier à `core-L7b`, qui a le conducteur) | §3.7, §9 |
| 185 | (m8 ; **précise** le point 136) le manuel (`docs/manual/modules.md`) dit ce que le motif de conformité voit : une poignée sur la même ligne qu'un contenant partageable. Ce qu'il ne voit pas, comme `Mutex<State>` avec un `State` qui tient la poignée, revient à la relecture | §3.7 |
| 186 | (conformité des points 170 à 185 ; **précise** les points 170, 174, 177, 178 et 184) (a) **Le bloc du point 155 dit un seul refus par cas** : une ouverture par une poignée révoquée rend `TaskError::OwnerRevoked` (point 170) ; `module.handle_revoked` reste le refus de la seule publication d'un fait par une boîte révoquée. (b) **La réserve de la liste des fils surveillés (point 178)** : la façade donne à l'hôte la valeur résolue de `task.max_dedicated_threads`, avec les autres valeurs qu'elle lui donne, et la redonne quand elle change ; l'hôte retire les fils finis de la liste avant d'appeler `close_owned`, et agrandit la réserve au nœud S3 à ce changement seulement (une allocation hors d'un pas). Un arrêt n'alloue pas tant que la valeur ne monte pas. (c) **Le drapeau de service (point 184 (b))** est aussi effacé au début de la vie suivante : une demande qui croise la révocation ne sert pas la vie neuve au-delà d'un `serve` de trop, sans danger. (d) **Une tâche fixe (point 170)** déjà postée court une fois (point 57) ; seule la lecture d'avant l'ouverture la refuse. (e) **Une offre absente (points 132 et 177)** : `take_offer` et `take_host_offer` rendent l'erreur, et le module décide ; le refus du point 132 est celui d'un preneur qui la propage. Un rallumage dont le bail d'avant vit encore attend comme au point 132 (c), puis échoue avec `module.offer_held` passé le délai du point 101. Deux modules qui prennent la même offre de l'hôte sont refusés au lancement par `module.offer_taken_twice`. (f) **Les lots** : `module.status` qui rend le nom de la capacité (point 174) et `Outcomes::give` qui réveille par le tableau (point 184 (c)) sont au temps de l'hôte de `core-L6` ; `takes_from_host` et `take_host_offer` sont à `core-L6b`, et le bloc le marque ; `LeftOver::kinds()` suit le point 180 comme toute lecture publique | §3.7, §4, §14 |
| 187 | (retouches de la conformité du contrat, arrêt de l'auteur de `core-L6` ; **précise** le point 170) **Une minuterie demande une barrière de plus.** Pour une voie et pour un fil, les deux lectures du point 143 suffisent. Pour une minuterie, l'hôte qui ferme une vie et la poignée qui arme peuvent se manquer tous les deux : la poignée pose donc une barrière `SeqCst` entre l'armement et sa seconde lecture, appariée à une barrière à la fin d'une vie. La ligne « Coût » du point 170 se lit : « les deux lectures du point 143 ; pour une minuterie, une barrière de plus entre l'armement et la seconde lecture, appariée à une barrière à la fin d'une vie ». Coût : à l'armement d'une minuterie et à la fin d'une vie seulement, jamais dans un pas ni par image. Lot : `core-L6` (codé) | §3.7, §4 |
| 188 | (`commandes.md` amendement 43 point 10 ; **précise** le point 110 et le bloc du point 155) **Ce qu'un module garde pour sa vie suivante.** `StopContext::keep_for_next_life(&mut self, kept: Box<dyn Any + Send>)` : l'hôte garde la valeur tant que le module est éteint et la rend par `PrepareContext::take_kept` à sa préparation suivante (le même lecteur que pour une préparation bloquée, point 110 ; une valeur gardée à l'arrêt et une valeur d'une préparation bloquée ne coexistent jamais : la seconde remplace la première). La valeur est lâchée quand l'hôte finit ou que le module quitte l'hôte. Coût : rien sur le chemin d'une image ; une boîte par arrêt qui garde. Premier usage : la sonnette du lien. **Remplacé par le point 192** : rien de ce point ne se code | bloc du point 155, §3.16 point 5 |
| 189 | (`commandes.md` amendement 43, besoin du second temps de `commandes-L3`) **Le registre gelé partagé, pour un fil d'un module.** `PrepareContext::shared_commands(&self) -> Arc<Registry>` : une copie du pointeur partagé que `PrepareInputs` tient déjà, prise à la préparation, jamais dans une image ; `commands(&self) -> &Registry` reste pour le reste. Un fil dédié qui sert des appels (le lien) en a besoin pour toute sa vie. Lot : `modules-garde` (point 192). Essai : `a_prepared_module_holds_the_registry_on_its_thread` | bloc du point 155 |
| 190 | (`commandes.md` amendement 43 point 11) **La façade prend ses numéros de source du registre** (`Registry::take_source_number`), au lieu de `SAVES_SOURCE = 1` et `AGENT_SOURCE` écrits : la source des sauvegardes d'abord, puis celle de l'agent, après le gel. Lot : `core-L7b`, après `commandes-sources` (`crates/t3dd_engine/src/service_only/mod.rs`, `crates/t3dd_engine/src/host/mod.rs`, `crates/t3dd_engine/src/boot/mod.rs` ; la façade prend ses deux numéros juste après le gel, avant toute préparation d'un module). Essai : `the_host_sources_come_from_the_registry` | §3.16 |
| 191 | (`commandes.md` amendement 43, ce que le module `link` demande au contrat ; **constat**, rien d'autre à écrire) Déjà au contrat : le fil dédié (`ModuleOpener::spawn_dedicated`, point 57 et bloc du point 155), les réglages à chaque changement (`RunningModule::settings_changed`), l'arrêt qui prie ses fils et ne les attend pas, l'hôte qui les surveille avec la marge `module.thread_stop_grace_ms` (point 101). Le module `link` ne nomme pas de `stop_wait` : son `stop` sonne la boucle, qui ferme ses connexions et rend ses sources à son réveil suivant, bien sous la marge. Manquaient : la valeur confiée à l'hôte pour toute sa vie (point 192), le registre partagé (point 189) ; la plage de numéros de source n'est pas au contrat, c'est le registre qui les donne (`commandes.md` amendement 43 point 11, point 190) | bloc du point 155 |
| 192 | (A-M3, A-M6 ; **remplace** le point 188) **Ce qu'un module confie à l'hôte pour toute sa vie.** `PrepareContext::keep_for_host(&mut self, value: Arc<dyn Any + Send + Sync>)` et `PrepareContext::kept_for_host(&self) -> Option<Arc<dyn Any + Send + Sync>>`. Une valeur par module ; un second dépôt remplace le premier. L'hôte la tient dans sa table des modules présents jusqu'à sa propre fin, quelle que soit l'issue de chaque préparation (échec, panique, abandon) et de chaque arrêt : une préparation la lit, elle ne la prend jamais. `take_kept` (point 110, la préparation bloquée) ne change pas et ne la touche pas. Coût : une boîte par vie de l'hôte, rien sur le chemin d'une image. Premier usage : la sonnette du lien (`commandes.md` amendement 43 point 17). `StopContext::keep_for_next_life` du point 188 ne s'écrit pas. Remplacer « Lot : `core-L6b` (`crates/t3dd_module/src/stop.rs` ou le fichier de `StopContext`, `src/prepare.rs`, l'hôte qui garde). Essai : `a_value_kept_at_stop_comes_back_at_the_next_prepare` » par « **Remplacé par le point 192** : rien de ce point ne se code ». Remplacer « Lot : `core-L6b` (`crates/t3dd_module/src/prepare.rs`). » par « Lot : `modules-garde` (point 192). ». Remplacer « Manquaient : la valeur gardée d'une vie à l'autre (point 188) » par « Manquaient : la valeur confiée à l'hôte pour toute sa vie (point 192) ». **Lot neuf `modules-garde`**, sur le chemin de la première fenêtre : ce point et le point 189 (`shared_commands`) ; fichiers `crates/t3dd_module/src/prepare.rs` et `crates/t3dd_module/src/host/mod.rs` (la table qui tient la valeur) ; il n'attend que `core-L6`. Essais : `a_value_kept_for_the_host_survives_a_failed_preparation`, `a_value_kept_for_the_host_survives_a_panicking_preparation`, `a_value_kept_for_the_host_survives_an_abandoned_preparation`, `a_prepared_module_holds_the_registry_on_its_thread` | bloc du point 155, points 188 à 191 |
| 193 | (A-M7 ; **corrige** le point 190) Remplacer « (`crates/t3dd_engine/src/service_only/mod.rs`, `crates/t3dd_engine/src/host/mod.rs`) » par « (`crates/t3dd_engine/src/service_only/mod.rs`, `crates/t3dd_engine/src/host/mod.rs`, `crates/t3dd_engine/src/boot/mod.rs` ; la façade prend ses deux numéros juste après le gel, avant toute préparation d'un module) ». Dans les deux endroits, remplacer « (`commandes.md` `commandes.md` amendement 43 » par « (`commandes.md` amendement 43 » | points 188, 190 |
| 194 | (arrêt B de `gpu-L1` ; **précise** le point 113) **Un module déclare les ressources que lisent ses commandes.** `ModuleDeclarations::resources(&mut self, set: &'static ResourceSet)` (pur, comme `components`), et le lecteur de l'hôte `resource_sets(&self) -> &[&'static ResourceSet]`. **Qui les inscrit et quand** : la façade, au lancement, pour chaque module présent, allumé ou non, dans l'ordre du projet. Elle passe chaque jeu à `TypeRegistry::declare_resources` avant de figer les types, par le même chemin que les jeux de composants. Un nom de ressource hors des domaines du module est refusé au gel par la règle de `freeze_resources`, et le refus nomme le module. **Installation, arrêt, rallumage** : le type reste déclaré pour toute la vie du registre des types, et seule la valeur va et vient. `install` insère la ressource et l'inscrit dans `StartOutput::resource` (`HeldResource`). L'hôte la retire à l'arrêt, à l'abandon et à la panique (point 137). Un rallumage l'insère de nouveau. **Coût** : une entrée de type par jeu déclaré, au lancement ; rien par pas ni par image. Un module éteint ne tient aucune ressource dans le monde. **Lots** : `core-L6`, second temps (`crates/t3dd_module/src/declarations.rs` : la méthode, le lecteur et leur doc) ; `core-L7b` (l'inscription par la façade). Essais : `module_resource_sets_reach_the_host` (`core-L6`), `a_module_resource_is_declared_before_the_freeze` et `a_module_resource_outside_its_domain_is_refused` (`core-L7b`) | §3.7, §4 |
| 195 | (arrêt C de `gpu-L1` ; **précise** les points 93 et 189) **Un module en marche émet ses propres sujets, par une poignée faite à sa préparation.** Le sujet se déclare déjà dans le `CommandSet` du module (`topics`). `PrepareContext::emitter(&self, topic: &'static str) -> Result<TopicEmitter, EngineError>` cherche le sujet une fois (`Registry::topic`). Il refuse un sujet absent des jeux de commandes du module (`module.topic_not_its_own`, code neuf au §9). `TopicEmitter` est `Clone + Send + Sync` : il tient le registre partagé (point 189), le `TopicId` et la vie du module (point 92). Il peut vivre dans l'état de marche, dans un fil du module ou dans la ressource d'état (point 194). `TopicEmitter::emit(&self, payload: [u64; EVENT_PAYLOAD_WORDS]) -> bool` lit la vie, puis émet sur la piste principale, au pas 0 et sans invocation, comme l'hôte émet ses `module.*`. Une vie révoquée n'émet rien et rend `false`. **Coût** : une lecture atomique de la vie, plus `emit`, soit une lecture atomique quand personne n'écoute, sinon un enregistrement fixe dans une file sans verrou. Aucune allocation et aucun verrou ; permis partout, y compris dans un pas. **Pourquoi un événement et pas un fait** : un branchement ou un retrait de carte est un instant, et un client veut le voir venir sans relire la liste. L'état durable (le nombre de cartes, `gpu.*`) reste un fait publié. **Lot** : `modules-garde` (il tient `crates/t3dd_module/src/prepare.rs` et `host/mod.rs`, et a déjà `shared_commands`) ; fichier neuf `crates/t3dd_module/src/emitter.rs`. Essais : `a_running_module_emits_its_topic`, `an_emitter_of_a_dead_life_emits_nothing`, `a_topic_of_another_module_is_refused`, `emitting_unheard_costs_one_load` | §3.7, §4, §9 |
| 196 | (B, `modules-garde`, mineurs du point 192 ; **précise** le point 192) **La valeur confiée est écrite aussitôt dans la case de l'hôte, et survit à tout.** À la naissance de l'hôte, chaque module présent a une case partagée : un `Arc` d'un `Mutex<Option<Arc<dyn Any + Send + Sync>>>`. Ce verrou n'est jamais sur le chemin d'une image ni d'un lot de service. Il n'est pris que par la préparation du module (une à la fois) et par l'hôte à sa fin. À chaque postage, l'hôte donne au `PrepareJob` un clone de cette case, que le `PrepareContext` tient. `keep_for_host` y **écrit tout de suite**, sans attendre l'issue. Une panique (point 89), un échec ou un abandon (point 61) détruisent le contexte, mais pas la case, et la valeur reste. `kept_for_host` lit la case : après un dépôt fait dans la même préparation, il rend ce dépôt ; sinon, celui d'une vie d'avant. La valeur est un `Arc` : `kept_for_host` en rend un clone, qu'un fil du module garde pour toute sa vie (`Arc::downcast`). Pour le lien, c'est un `Arc<LinkDoorbell>`. **Un module rechargeable** (`reloadable`) : l'hôte vide sa case avant que le code du module ne soit déchargé, puisque la boîte tient du code de ce module ; le recharger de P7 l'appelle par `ModuleHost::forget_kept(&mut self, module: ModuleName)`, hors de toute image ; c'est le troisième preneur du verrou, avec la préparation et l'hôte à sa fin ; lot : le premier lot de P7 qui décharge le code d'un module. **Coût** : une prise de verrou sans concurrence par dépôt ou par lecture, dans une préparation ; rien par image ni par lot. Remplacer « `PrepareContext::keep_for_host(&mut self, value: Box<dyn Any + Send + Sync>)` et `PrepareContext::kept_for_host(&self) -> Option<&(dyn Any + Send + Sync)>` » par « `PrepareContext::keep_for_host(&mut self, value: Arc<dyn Any + Send + Sync>)` et `PrepareContext::kept_for_host(&self) -> Option<Arc<dyn Any + Send + Sync>>` » | §3.7, §4 |
| 197 | (B, R-M1 ; **précise** le bloc du point 155) les trois signatures de `modules-garde` entrent au bloc. Remplacer «    pub fn take_kept(&mut self) -> Option<Box<dyn Any + Send>>;         // what a blocked preparation kept» par «    pub fn take_kept(&mut self) -> Option<Box<dyn Any + Send>>;   pub fn shared_commands(&self) -> Arc<Registry>;   pub fn keep_for_host(&mut self, value: Arc<dyn Any + Send + Sync>);   pub fn kept_for_host(&self) -> Option<Arc<dyn Any + Send + Sync>>;   // take_kept: what a blocked preparation kept; the three others added by modules-garde: the frozen registry for a thread of the module (point 189), a value the host holds till its own end, written at once (points 192 et 196)» | §4 |
| 198 | (B, mineurs des points 195, 92 et 113 ; **précise** les points 113 et 195) (a) `TopicEmitter::emit` lit la vie sans verrou. Un appel qui l'a lue juste avant la révocation peut donc émettre **une fois** après elle, donc après `module.stopped`. C'est admis et dit au manuel : fermer cette fenêtre coûterait un verrou par émission. Un client ne tient pas pour faux un événement qui suit de près l'arrêt de son module. (b) Remplacer « Cette ressource ne tient ni poignée ni boîte (elles ne sont pas `Sync`, point 88) » par « Cette ressource ne tient ni poignée ni boîte (elles ne sont pas `Sync`, point 88) ; elle peut tenir un `ServiceRequester` (point 138) ou un `TopicEmitter` (point 195), qui sont `Sync` et n'ouvrent rien » | §3.7 |
| 199 | (A4 ; **précise** le point 148) Remplacer « À sa naissance, hors de toute image, l'hôte reçoit de la façade un `Arc<DeclIndex>` et un `Arc<FrozenTypes>`, une copie chacun faite une fois après le gel » par « L'hôte naît avant le gel, que ses déclarations nourrissent. Il reçoit un `Arc<DeclIndex>` et un `Arc<FrozenTypes>`, une copie chacun faite une fois après le gel, par la cible de `launch_recipe`, et les garde pour toute recette suivante (`types_changed` remplace les types) ». **Le tampon des rangs ne s'alloue pas sur un lot de service** : `ModuleHost::launch_recipe(&mut self, target: OwnedStepTarget, set_count: usize) -> Result<GraphRecipe, EngineError>` (lots : `core-L6`, la méthode ; `core-L7b`, l'appel avec `SettingsRegistry::set_count()`). La façade passe `SettingsRegistry::set_count()` au même appel, après le gel et avant tout lot, et l'hôte y réserve le tampon. La réservation au premier ensemble changé est retirée. Coût : une allocation au lancement. Essai : `a_first_set_change_allocates_nothing` (`core-L6`) | §3.7, §4 |
| 200 | (A1 ; `frame.md` amendement 21 points 30 et 31) `StepTarget::of_owned` ne s'écrit pas, et le code le tient déjà. `OwnedStepSettings::count(&self, key: SettingKey) -> Option<u32>` lit un nombre, et `GraphRecipe::compile` prête la cible dans sa propre portée, par une fermeture locale. Coût : aucun, c'est ce que faisait la cible empruntée | §4 |
| 201 | (A3 ; **précise** les points 123 et 147) Remplacer « passent chacun par une `BoundedQueue` de capacité 1 (`t3dd_collections`, sans verrou), réservée à la naissance de l'hôte » par « passent chacun par une `BoundedQueue` de capacité 1 (`t3dd_collections`, sans verrou). La file de la recette et `recipe_back` sont au tableau, réservées à la naissance de l'hôte. Celle du résultat d'une compilation et celle des valeurs `task.*` portent des types de la façade (`CompiledTrackGraphs`, `SchedulerConfig`) : elles sont à la façade, réservées à sa naissance. Le tableau n'en tient que les bits `COMPILED` et `TASK_VALUES` (point 147), que la façade lève et efface par `ModuleBoard::raise` et `take` ». Le code le tient déjà. Coût : inchangé | §3.7 |
| 202 | (A5 ; **précise** le point 159) **Les capacités, avant et après `Registry::set_capabilities`.** Jusqu'à `core-L6b`, qui écrit l'appel une fois `commandes-L15` fusionné, le nœud S3 n'écrit pas les capacités. La porte, `host.describe` et `engine.info` voient l'ensemble de départ : celui du type d'hôte et des modules allumés au lancement (point 169). Une capacité retenue en marche, par exemple `gpu` sous `gpu.headless = none`, est donc encore dite présente. Une commande qui l'exige passe la porte, et le module répond lui-même par son code. C'est un écart dit, sans coût. **`core-L6b`** écrit l'appel de S3 dès que `commandes-L15` a fusionné : il dépend déjà de ce lot. Essai : `capabilities_follow_the_installed_modules` (`core-L6b`) | §3.7, §14 |
| 203 | (A6 ; **confirme** le point 153 (4)) seuls les modules qui portent un système ou une famille sont comparés. Un module sans l'un ni l'autre ne change pas les graphes de pas. Ses nœuds de service (`with_node`) sont dans le gabarit quel que soit son état, et se taisent par leur présence. Son allumage ne demande donc aucune compilation. Le code le tient. Essai : `enabling_a_module_without_systems_compiles_nothing` (`core-L6`) | §3.7 |
| 204 | (A2 ; **précise** le §9 et le point 42) Remplacer « projet, scène, session » par « projet, session ». Une scène ne porte que des valeurs par monde, et un état au lancement de l'hôte n'en est pas une : le mécanisme des réglages refuse la scène hors d'une portée `track` (`setting.not_per_track`). Le code le tient | §9 |
| 205 | (D.1 ; **précise** le §3.7, étape du lancement qui pose le réveil du journal) **Un seul hôte en marche par processus, mais autant d'hôtes successifs qu'on veut ; le réveil du journal suit celui qui tourne.** **Poser** : `t3dd_journal::set_idle_waker(waker) -> Result<IdleWakerHold, JournalError>`. Un drapeau atomique « tenu », pris par comparaison-échange, refuse un second réveil tant que le premier est tenu (`journal.idle_waker_already_set`, le code qui existe). La façade rend alors le refus du lancement `engine.host_already_running` (code neuf au §9), qui nomme l'hôte en marche. **Retirer** : `RunningHost` garde `IdleWakerHold` et le lâche à l'arrêt, après la fin de la boucle. Ce retrait monte une génération (`AtomicU64`) et retire le réveil de sa place. **La place** : une `BoundedQueue<(u64, Waker)>` de capacité 1 (`t3dd_collections`, sans verrou), au lieu du `OnceLock`. L'écrivain qui a pris la marque retire le couple, réveille, puis le remet seulement si la génération n'a pas bougé. Un couple d'une génération passée, remis dans une course, est jeté par la pose suivante. Un réveil vers une boucle finie ne fait rien. **Coût** : le chemin d'une écriture ne change pas (la même lecture de la marque) ; un réveil coûte un retrait et un dépôt sans verrou, une fois par repos. Ni verrou, ni allocation, ni `unsafe`. **Lot** : `journal-reveil-hote`, neuf, petit, hors du chemin de la fenêtre (un hôte de fenêtre est seul dans son processus). Fichiers : `crates/t3dd_journal/src/writer.rs` et son essai ; exceptions `crates/t3dd_engine/src/boot/mod.rs` (la pose et le refus), `crates/t3dd_engine/src/stop.rs` (le retrait) et `crates/t3dd_engine/tests/l7a_host.rs` (le garde `alone()` pris par chaque essai qui lance un hôte, et le retrait du vidage de D.2). Règle de fusion avec `core-L7b`, qui tient `boot/mod.rs` : le second à fusionner reprend `develop` et garde les lignes de l'autre. Essais : `a_host_launched_after_another_is_woken_by_the_journal`, `a_second_running_host_is_refused`, `a_wake_racing_the_stop_never_blocks_the_next_host` (`crates/t3dd_journal`), `journal_write_path_is_unchanged` (le compte des opérations atomiques d'une écriture, celui d'aujourd'hui) | §3.7, §4, §9, §14 |
| 206 | (D.2 ; correctif à part, avant `journal-reveil-hote`) **L'essai juge le repos sur la boucle seule.** Dans `service_only_loop_sleeps_at_rest`, le repos se lit comme `state.asleep()`, puis `t3dd_journal::drain()` (ce que d'autres fils du processus d'essai ont écrit, comme `drain_journal` de `src/service_only/tests.rs`), puis `!t3dd_journal::any_ring_pending()`. Ce qu'il garde, une boucle au repos qui ne tourne pas à vide (au plus un lot par sommeil), ne change pas. **Écarté** : faire prendre `alone()` aux deux essais du fichier qui ne le prennent pas, `boundary_reader_reads_the_declared_sets` et `journal_ring_rule_reads_its_declared_settings` (`memory_rules_follow_each_of_their_factors` le prend déjà). Cela ne ferme pas la cause : le réveil reste celui du premier hôte, et un fil d'un hôte précédent peut encore écrire. `journal-reveil-hote` reprend l'essai à sa forme d'avant, une fois le réveil à l'hôte qui tourne | §12 |
| 207 | (M1 ; **précise** le point 205) **Aucun réveil ne se perd.** L'écrivain qui réveille suit cette boucle. (1) Prendre la marque « armé ». S'il ne l'a pas, il a fini. (2) Retirer le couple de la place. (3a) **S'il l'a** : réveiller, remettre le couple (si la génération n'a pas bougé), puis effacer « réveilleur dehors » par comparaison-échange. Si « manqué » est levé à ce moment, l'effacer et réveiller une fois de plus, puis avoir fini. Une marque « armé » reposée par la boucle elle-même ne fait jamais réveiller deux fois. (3b) **Si la place est vide** (un autre écrivain tient le couple) : lever la marque « manqué » et a fini. **Un seul mot d'état** porte « armé », « réveilleur dehors » et « manqué » ; il ne change que par comparaison-échange, si bien que tout se lit dans l'ordre de ce seul mot, sans s'appuyer sur `SeqCst` entre deux adresses. **Pourquoi rien ne se perd** : en (3b), le second écrivain pose la marque puis regarde la place, tandis que le premier remet le couple puis relit la marque. Toutes ces opérations sont dans le même ordre total (`SeqCst` de la place, barrière complète autour de la marque). Donc l'un des deux voit ce qu'a fait l'autre, et celui-là reprend la marque et réveille. **Entrelacement fautif d'avant, et ce qui le ferme** : W1 prend la marque et retire le couple ; la boucle fait son lot, réarme et se rendort ; W2 écrit, prend la marque et trouve la place vide. W2 repose la marque, et W1, en remettant le couple, la relit et réveille. **Coût** : quand la boucle ne dort pas, rien de plus par enregistrement (la même lecture de la marque) ; aucun verrou, jamais. Un réveil coûte un retrait, un dépôt, une relecture de la marque et l'appel du réveil, une fois par repos. Un écrivain réveille au plus deux fois par repos, sans attente active. **Essai** (`loom`, dans `crates/t3dd_journal/tests/journal_pending_model.rs`, à côté du modèle qui existe) : `no_wake_is_lost_while_the_waker_is_out`. Deux écrivains et la boucle, tous les entrelacements : à la fin, la boucle est réveillée ou voit l'anneau en attente, jamais aucun des deux | §3.7, §4 |
| 208 | (M2 ; **précise** le point 205) **La retenue se prend avant tout effet.** `t3dd_journal::hold_idle_waker(holder: &'static str) -> Result<IdleWakerHold, JournalError>` est la **première étape** de `start`, avant les horloges, la couche 0, l'ordonnanceur et `forget_posted_drain`. `holder` nomme le type et le profil de l'hôte (par exemple `game, development`). Un second appel pendant qu'une retenue vit rend `journal.idle_waker_already_set`, avec le nom de celui qui la tient. La façade le rend en `engine.host_already_running` (code neuf de `crates/t3dd_engine/src/boot/error.rs`, dans `codes::ALL`), qui nomme l'hôte en marche : rien du processus n'a été touché. Le réveil est donné plus tard, quand la boucle existe : `IdleWakerHold::set_waker(&self, waker: Waker)`. **La retenue se rend à sa destruction** : à l'arrêt, après la fin de la boucle, mais aussi quand un lancement échoue après elle ou qu'un essai panique, puisque la retenue tombe avec la pile. Sa destruction monte la génération et retire le réveil de sa place. **La place** est dans un `LazyLock`, parce que `BoundedQueue` n'a pas de constructeur constant : une allocation par processus, à la première retenue | §3.7, §4 |
| 209 | (M3 ; **précise** le §4 et le §3.7) Remplacer « pub fn set_idle_waker(waker: std::task::Waker);                           // once, by the facade, from frame.md's WakeHandle » par « pub fn hold_idle_waker(holder: &'static str) -> Result<IdleWakerHold, JournalError>;   pub struct IdleWakerHold;   impl IdleWakerHold { pub fn set_waker(&self, waker: std::task::Waker); pub fn holder(&self) -> &'static str; }   // taken at the first step of each host's start; the waker given once the loop exists, built from frame.md's WakeHandle; released at drop (stop, a failed start, a panic): the generation moves, the waker leaves its place ». Remplacer « type de la bibliothèque standard, posé une » par « type de la bibliothèque standard, posé par chaque hôte qui se lance et retiré à son arrêt (amendement 25 point 205) ; la première ». La phrase se lit alors « la première fois au démarrage par la façade… », juste pour le premier hôte d'un processus. Dans `frame.md`, remplacer « que la façade lui pose une fois au » par « que chaque hôte lui pose à son lancement et retire à son arrêt (`core.md` amendement 25 point 205), posé au ». La colonne « Où » du point 205 gagne « §4 » | §3.7, §4 |
| 210 | (M4 ; **précise** les points 156 et 199) Remplacer « `ModuleHost::launch_recipe(&mut self, target: OwnedStepTarget) -> Result<GraphRecipe, EngineError>` » par « `ModuleHost::launch_recipe(&mut self, target: OwnedStepTarget, set_count: usize) -> Result<GraphRecipe, EngineError>` ». Remplacer « `ModuleHost::launch_recipe(&mut self, target: OwnedStepTarget, set_count: usize)` » par « `ModuleHost::launch_recipe(&mut self, target: OwnedStepTarget, set_count: usize) -> Result<GraphRecipe, EngineError>` (lots : `core-L6`, la méthode ; `core-L7b`, l'appel avec `SettingsRegistry::set_count()`) ». Les deux textes sont uniques dans l'un ou l'autre ordre : dans le premier, la parenthèse de `set_count` n'est pas suivie d'un accent grave. Le code de `core-L6` est déjà juste | §4 |
| 211 | (mineurs 1 à 3 ; **précise** le point 196) (a) **La case ne s'empoisonne pas** : `keep_for_host` sort l'ancienne valeur sous le verrou et la lâche **hors du verrou**. Un verrou empoisonné se lit quand même (`PoisonError::into_inner`). (b) Remplacer « c'est le recharger de P7 qui l'appelle » par « le recharger de P7 l'appelle par `ModuleHost::forget_kept(&mut self, module: ModuleName)`, hors de toute image ; c'est le troisième preneur du verrou, avec la préparation et l'hôte à sa fin ; lot : le premier lot de P7 qui décharge le code d'un module ». Remplacer aussi « Il n'est pris que par la préparation du module (une à la fois) et par l'hôte à sa fin » par « Il n'est pris que par la préparation du module (une à la fois), par l'hôte à sa fin et par `forget_kept` ». (c) Essai en plus, à `modules-garde` : `a_value_kept_in_the_same_preparation_is_read_back` | §3.7 |
| 212 | (mineur 4) Dans le point 197 et dans le bloc du point 155, « (points 192, point 196) » se lit « (points 192 et 196) », dans les deux endroits ; l'agent qui conduit le corrige à la main. Dans le bloc, les quatre fonctions écrites sur une seule ligne de `PrepareContext` peuvent prendre une ligne chacune, au même endroit | §4 |
| 213 | (mineur 5 ; **précise** le point 198) (a) La page est `docs/manual/modules.md`, écrite par `modules-garde`. (b) Une ressource du monde qui tient un `TopicEmitter` ou un `ServiceRequester` y tient un `Arc` du registre ou du tableau. C'est de l'infrastructure, permise par DEC-115 : elle est unique, prise hors d'une image et visible par commande. Ce n'est pas une donnée de jeu | §3.7 |
| 214 | (mineur 6 ; **précise** le point 199) Dans `reglages.md`, remplacer «    pub fn take_changed_sets(&mut self) -> &[usize];                // S3» par «    pub fn take_changed_sets(&mut self) -> &[usize];   pub fn set_count(&self) -> usize;   // S3; set_count: the sets of the frozen registry, read once by the host at launch_recipe (core.md amendment 25 point 199)». Lot : `core-L6`, exception sur `crates/t3dd_settings/src/registry/mod.rs`, déjà écrite | §4 |
| 215 | (mineur 7 ; **précise** le point 84) **Exceptions de `core-L6` en plus** : `crates/t3dd_tasks/src/graph/mod.rs` (la ligne d'export de `GraphCompiler`) ; `crates/t3dd_frame/tests/l3b_cases/birth.rs` (l'essai de l'avis et son compteur) ; `crates/t3dd_project/tests/project/support.rs` (les manifestes et le contrat d'essai) ; `crates/t3dd_project/src/catalog.rs`, ses seuls essais unitaires. Dans `P1-lots.md`, ligne `core-L6`, remplacer « (point 200 et suivants) » par « (`core.md` amendement 25 point 215) », avec le numéro versé à la place de point 215 | §14 |
| 216 | (mineur 8 ; **précise** le point 202) Remplacer « Jusqu'à `commandes-L15`, le nœud S3 n'écrit pas les capacités » par « Jusqu'à `core-L6b`, qui écrit l'appel une fois `commandes-L15` fusionné, le nœud S3 n'écrit pas les capacités ». L'écart est inscrit au §13, avec sa fin à `core-L6b` : tant qu'il dure, `engine.info` et `host.describe` disent l'ensemble de départ | §3.7, §13 |
| 217 | (mineur 9 ; **précise** le point 205) **Fichiers** : en plus, `crates/t3dd_journal/src/lib.rs` (l'export de `IdleWakerHold` et `hold_idle_waker`) et `crates/t3dd_engine/src/boot/error.rs` (le code neuf). **Les essais et leur place** : `no_wake_is_lost_while_the_waker_is_out` et `a_wake_racing_the_stop_never_blocks_the_next_host` sont deux modèles `loom` dans `crates/t3dd_journal/tests/journal_pending_model.rs`. `a_host_launched_after_another_is_woken_by_the_journal` et `a_second_running_host_is_refused` lancent un hôte : ils sont dans `crates/t3dd_engine/tests/l7a_host.rs`. `journal_write_path_is_unchanged` devient un modèle `loom` qui compte les accès atomiques d'une écriture quand la boucle ne dort pas : une lecture de la marque, comme aujourd'hui | §12, §14 |
| 218 | (mineur 10 ; **précise** le point 206) Remplacer « faire prendre `alone()` aux trois autres essais du fichier, `boundary_reader_reads_the_declared_sets`, `memory_rules_follow_each_of_their_factors` et `journal_ring_rule_reads_its_declared_settings` » par « faire prendre `alone()` aux deux essais du fichier qui ne le prennent pas, `boundary_reader_reads_the_declared_sets` et `journal_ring_rule_reads_its_declared_settings` (`memory_rules_follow_each_of_their_factors` le prend déjà) ». Le lot du point 206 est `essai-repos-service`, écrit (`38f82eda`) | §12 |
| 219 | (mineur 12) Dans `commandes.md`, remplacer « (macOS, iOS, tvOS, visionOS ; amendement 43 point 7) » par « (macOS, iOS, tvOS, visionOS ; amendement 43 point 7 ; la lecture de la clé hors de macOS est `[à vérifier : iOS]`) » | §10 |
| 220 | (A, M1 ; **précise** le §4 et le point 157 ; le design suit le code, comme au point 175) **Les signatures publiques de l'hôte des modules** sont celles posées au bloc du point 155, sous le commentaire `t3dd_module: the host of the modules`. **Ne restent pas publics** (`pub(crate)`) : `ModuleBoard::names` et `PresentNames`, `ModuleBoard::present_place` et `ModuleBoard::directory`, que seules les commandes de la crate emploient. Sont **internes** aussi `ModuleServiceNode` et `ModuleTrimNode`, que seule la recette construit ; la réexportation de `lib.rs` est retirée. `ModuleHost::state_of` est **retiré** : il fait doublon avec `ModuleBoard::state_of`, et les essais lisent par `board()`. **Ce qui reste public** est employé par la façade (`core-L7b`) ou par les essais d'intégration de `crates/t3dd_module/tests`. **Les `Arc`** sont de l'infrastructure de l'hôte, unique, prise hors d'une image et visible par commande (DEC-115) ; aucun n'est une donnée de jeu. `board()` rend `Arc<ModuleBoard>`, que tiennent le registre des commandes et la source du conducteur. `types_changed` reçoit `Arc<FrozenTypes>`, partagé avec le travail qui compile. `attach_commands` reçoit `Arc<Registry>`, le registre gelé que lisent les préparations. Coût : aucun, ce sont les mêmes appels. Lot : `core-L6` | §4 |
| 221 | (B, M5 ; **précise** les points 69, 117 et 127) Les essais `a_refused_binding_is_carried_again_once`, `a_refused_installation_fails_its_starts` et `a_retried_authority_graph_comes_in_force_when_installed` sont à `core-L7b`. Ce qu'ils jouent est à la façade : le report d'une liaison refusée, la lecture de `bundle.step_graph_refused`, l'avis d'un graphe réinstallé. Côté hôte, `a_failed_compilation_fails_its_starts` et les essais du point 116 jouent `graphs_refused` et `graphs_in_force`. Remplacer « Essais : `graph_recipe_compiles_without_the_host`, `graphs_wanted_reads_the_board` » par « Essai : `graph_recipe_compiles_without_the_host` (`graphs_wanted_reads_the_board` est rayé : la méthode est retirée par le point 129) ». **Restent à `core-L6`** et s'y écrivent : `stopped_module_node_plans_nothing`, `a_newer_generation_still_installs` et `preparation_is_posted_at_the_next_service` | §12, §14 |
| 222 | (C, M7 et m16 ; **précise** le §9 et le point 174) Remplacer « **bloqué** (seconde passe, DEC-142 : la capacité qui manque et sa raison, §3.2) ; domaines ; `requires` ; `needs` » par « **bloqué** (DEC-142) avec la capacité qui manque ; la raison va au journal avec le module et l'invocation ; `module.status` donne la capacité et la tête de son empreinte, que porte `module.blocked` (point 174) ; domaines ; `requires` ; `needs` déclarés (leur lecture par l'hôte est à `core-L6b`) ». Remplacer « (défaut du projet, profil de lancement, commande et invocation, besoin d'une scène) » par « (lancement de l'hôte, commande et invocation, échec, arrêt de l'hôte ; le besoin d'une scène vient avec son lot) ». **Champ par champ** (M7) : `module.list` rend `needs` et, pour un module bloqué, la capacité (`core-L6`). `module.describe` rend `systems`, les noms des `SystemDecl` déclarés, et `last_cause`, la cause du dernier changement d'état de ce module, gardée à son entrée (une lecture atomique) et dite même quand l'historique l'a perdue, ou rien avant son premier changement (`core-L6`). `module.status` rend la piste et le nombre de lots d'un mode d'autorité reporté (point 223 (2), `core-L6`), et la façade les écrit (`core-L7b`). **Aucune promesse n'est retirée**, hors de la raison d'un blocage, qui va au journal. Coût : des lectures, au fil de l'appelant, hors d'une image | §9 |
| 223 | (D, M6 ; les quatre essais laissés) (1) (**précise** le point 70) `a_lot_without_the_host_loses_no_set` (`core-L6`). La branche du nœud S3 sans hôte passe par `ModuleBoard::take_missed(&self, settings: Option<&mut SettingsService>)`, interne à la crate, qu'un essai unitaire joue avec un service des réglages. Il vérifie qu'aucune passe ne s'accumule et que `settings_missed` et son compte montent. Puis, au premier `serve` qui prête le registre, le socle, puis chaque module en marche, reçoivent tous leurs ensembles, tous champs marqués. Le même chemin joué par un vrai lot du conducteur est à `core-L7b` : `a_facade_lot_without_the_host_loses_no_set`. (2) (**précise** le point 133) `graphs_back_with_their_mode_are_carried_again_uncounted` est à `core-L7b`. `core-L6` ajoute `ModuleBoard::authority_carried(&self, track: TrackId, lots: u32)`, que la façade appelle à chaque report : deux écritures atomiques par report. Essai `module_status_says_the_carried_authority` (`core-L6`). (3) (**précise** les points 70 et 74) `GraphRecipe::compile` refuse un gabarit de service qui n'est pas celui de la piste principale (`ServiceTemplate::is_main`, qui sert enfin), avec le code neuf `module.recipe_not_main` à la ligne « codes et sujets de l'hôte des modules » du §9 et dans `codes::ALL`. Coût : un test à la compilation, hors d'une image. Essai `module_nodes_only_in_the_main_service_graph` (`core-L6`) : sur `ServiceTemplate::main`, S3 est au rang 0 avant le vidage et le vidage des modules vient après ; sur un gabarit d'une autre piste, la compilation est refusée. (4) Remplacer « qui compte aussi zéro horloge lue » par « qui le prouve sans allocation ; le repos ne lit aucune horloge : la relecture le vérifie (dans `ModuleHost::serve`, la première lecture suit le retour du repos ; le nœud n'en lit aucune), et le lot `horloge-comptee` (`t3dd_base`) y ajoute le compte par essai ». **Lot neuf `horloge-comptee`**, hors du chemin de la fenêtre. Il écrit un compteur des lectures de `MonotonicClock` sous une option d'essai de `t3dd_base` (nom proposé : `clock-count`), inscrite à la liste des options du contrôle du graphe des crates, absente de toute construction livrée, et comptée par fil (comme le compteur d'allocations), puisque les essais tournent en parallèle, donc sans coût en jeu, et le compte au repos dans `serving_at_rest_allocates_nothing`. Fichiers : `crates/t3dd_base/src/time.rs` et ses lignes de `Cargo.toml` ; exception sur `crates/t3dd_module/tests/cases/host.rs`. Il part après `core-L6b` et `copies-modules`, qui tiennent ce fichier d'essai | §3.7, §9, §12, §14 |
| 224 | (E, M3 ; **précise** les points 124 (1), 137 et 151) `module.started` et `module.stopped` portent, après l'instant (le quatrième mot), un **cinquième mot**. Il donne la sorte de la cause (`host_start`, `command`, `failure`, `host_stop`, celle de `ChangeCause`), (octet bas : 0 `host_start`, 1 `command`, 2 `failure`, 3 `host_stop`), plus un bit « inchangé » (bit 8) pour la fin d'une demande défaite (« n'avait pas tourné », « était en marche »). Le **sixième mot** porte la tête de l'empreinte du code (`module.panicked`, `module.requirement_failed`, `module.start_cancelled`), ou 0 sans code, comme `module.start_failed`. La doc des deux sujets le dit. Coût : deux mots déjà présents dans le contenu fixe d'un événement, à un changement seulement. Essais : `a_panicking_serve_turns_its_module_off` lit le code dans l'événement ; `an_undone_request_ends_its_waits` lit le bit « inchangé » (`core-L6`) | §9 |
| 225 | (M2 ; **précise** les points 110, 133 et 174) **Ni la capacité d'un module bloqué, ni le dernier refus de graphes ne passent par un verrou.** (a) **La capacité** : `PrepareContext::blocked` interne le nom de la capacité (`t3dd_collections::intern`), dans la préparation, un travail de fond, jamais dans une image. L'issue porte ce `NameId`. Au nœud S3, l'hôte le range dans un mot atomique de l'entrée du module (`AtomicU64` : 0 pour aucun, sinon le numéro plus un), et l'efface au déblocage ou à la fin de la vie. L'issue porte aussi la tête de l'empreinte du nom, calculée dans la préparation : `module.blocked` et `module.status` la donnent même quand l'internement a été refusé. Un blocage par `needs` (`core-L6b`) prend le nom interné à la déclaration, au lancement, jamais au nœud S3. Une commande le lit d'une lecture et rend le texte par `name_text`, sans verrou. Un nom que l'internement refuse (table pleine) fait rendre `blocked` avec le seul code et sa raison au journal ; la case reste à 0, et `module.status` dit « capacité inconnue ». (b) **Le dernier refus** : `graphs_refused`, appelé au cycle du conducteur, écrit deux mots atomiques : la tête de l'empreinte du code d'abord, puis la génération (écriture `Release`), comme `module.start_failed` porte la sienne. `module.status` lit la génération (`Acquire`), puis le code, puis la génération encore, et relit si elle a bougé : la paire rendue a toujours été écrite ensemble. `module.status` lit les deux et retrouve le texte du code dans la liste des codes du registre, au fil de l'appelant, hors d'une image. **Retirés** : `BoardEntry::blocked_by: Mutex` et `HostCounts::refused_code: Mutex`. Il ne reste alors, pendant le jeu, que le verrou court de la boîte de faits (point 59), que le nœud S3 ne fait qu'essayer de prendre. **Coût** : à un blocage, un internement en fond et une écriture atomique au nœud S3 ; à un refus, deux écritures atomiques ; au repos, rien. Essai : `blocked_capability_and_last_refusal_read_while_they_change` (`core-L6`). Un fil écrit en boucle pendant qu'un autre lit `module.status`, sans verrou ni allocation du côté qui écrit, et aucune lecture ne rend un nom ou un code qui n'a jamais été écrit, ni un code avec la génération d'un autre refus | §3.7, §9 |
| 226 | (B1 ; **précise** le point 49) le refus vaut aussi pour l'**essai à blanc** (le plan de `module.enable` et `module.disable`), avec le même code et le même message. Il se fait avant `board.request`, quand un des modules à basculer, y compris par `cascade`, porte `switch_needs_admin`. Le message nomme le module. Le point 49 dit le reste ; l'essai est `switching_an_admin_module_is_refused_for_now` (point 127, `core-L6`), qui joue les deux formes. Coût : un test par module à basculer, à une commande seulement | §9 |
| 227 | (zone A M2, zone B M4 ; **précise** les points 116, 129 et 153 (4)) **Le raccourci « jeu voulu égal au jeu en vigueur » ne vaut que si rien n'est en vol.** Remplacer « quand le jeu voulu est égal au jeu en vigueur (une demande défaite), le nœud S3 ne bâtit pas de recette » par « quand le jeu voulu est égal au jeu en vigueur (une demande défaite) **et qu'aucune recette plus neuve n'est en vol** (une recette est en vol quand elle est bâtie et n'est ni entrée en vigueur ni refusée, elle ou une plus neuve ; point 238 (f)), le nœud S3 ne bâtit pas de recette ». Sinon, il bâtit la recette, et `post_recipe` remplace celle qui n'a pas été prise. Le raccourci compte comme recette bâtie : la dernière génération bâtie passe à la voulue, en même temps que la génération en vigueur. Lots : `core-L6` (le raccourci) ; `core-L7b` (la règle de `take_recipe`). **Le contrat de `take_recipe`** : la façade jette une recette dont la génération ne dépasse pas `generation_in_force()`, et un résultat de compilation plus vieux que la génération en vigueur, comme le dit le point 116. Elle n'a jamais deux jeux en vol. Coût : une comparaison de plus, à un changement seulement. Essai : `a_quick_off_then_on_keeps_the_module_systems` (`core-L6`). Un module éteint puis rallumé pendant qu'une recette est en vol, puis les graphes installés : les systèmes du module sont dans le graphe des pas | §3.7 |
| 228 | (zone A M3 ; **précise** le point 117) Remplacer « chaque module dont l'allumage est marqué au plus g et qui attend est abandonné » par « chaque module dont l'allumage est marqué au-dessus de la génération en vigueur et au plus g, et qui attend des graphes, est abandonné ». Un module dont les graphes sont déjà en vigueur n'échoue pas pour le refus des graphes d'un autre. Le test ne va que dans `graphs_refused`, pas dans `waits_for_graphs`, que `graphs_in_force` emploie après avoir monté la génération. Coût : une comparaison par module qui attend, à un refus. Essai : `a_refusal_spares_a_module_whose_graphs_are_in_force` (`core-L6`) | §3.7 |
| 229 | (zone A M4, zone B M1 ; **précise** les points 61 et 89) **Une issue qui ne vient pas de la préparation en cours est jetée sans un mot.** `Outcome` porte le numéro de la vie (point 92). `take_outcome` ne prend une issue que si le module est en préparation et que la vie est la sienne ; sinon il la laisse tomber, sans historique, sans événement et sans échec. Ainsi, un travail que l'ordonnanceur refuse (`JobTableFull`, `BlockingWithoutWorker`, `Stopping`), dont la destruction pose « interrompue », ne fait ni un second « éteint », ni échouer un rallumage. Coût : une comparaison par issue reçue. Essai : `a_refused_preparation_job_leaves_no_stray_outcome` (`core-L6`). Un ordonnanceur sans worker pour les travaux bloquants, puis `module.enable` deux fois : le second échec dit le vrai code, et l'historique n'a qu'une extinction | §3.7 |
| 230 | (zone A M5 ; **précise** les points 61 et 104) **L'arrêt de l'hôte ferme aussi la vie d'un module en préparation.** Pour ce module, `stop_all` fait l'abandon du point 61 : l'allumage est dit annulé (`module.start_failed`, cause `HostStop`, code `module.start_cancelled`), puis `end_life` révoque les poignées, ferme ce qui est ouvert (`close_owned`) et range chaque fil vivant dans la liste d'attente (point 186). `LeftOver` les dit, et ce qui a été offert est lâché. L'issue tardive est jetée par la règle du point 229. Coût : à l'arrêt seulement. Essai : `stop_all_during_a_preparation_closes_its_life` (`core-L6`) | §3.7 |
| 231 | (zone B M2 et M3 ; **précise** les points 116 et 133) (a) Ce qui change l'état voulu est **la demande** (`asked_on`), ce que lit la recette, et jamais l'octet d'état affiché. Remplacer « (une demande qui annule la précédente ne l'augmente pas) » par « (une demande qui annule la précédente l'augmente aussi : l'état voulu se lit sur la demande, et le raccourci du point 153 (4) la règle sans rien compiler) ». Une demande défaite fait donc monter la génération voulue, et le raccourci du point 227 la règle sans rien compiler quand rien n'est en vol. Essai : `a_request_during_preparation_is_in_the_next_recipe` (`core-L6`). (b) **Le mode d'autorité attendu s'efface** quand les graphes de la recette bâtie pour ce mode entrent en vigueur (`graphs_in_force`), ; un refus le laisse attendu, noté « attendu, compilation refusée » avec le code (points 133 et 163), et la recette suivante le reprend. `module.status` ne le dit plus, et les recettes suivantes ne le portent plus. Coût : une écriture atomique à ce moment. Essai : `the_awaited_authority_clears_once_in_force` (`core-L6`) | §3.7 |
| 232 | (zone A M1 ; **précise** les points 132 et 140) **Un preneur qui attend l'issue de celui qui offre laisse le nœud au repos.** Seule l'attente d'un fil d'une vie d'avant garde le drapeau de travail levé (point 140), puisque sa fin ne réveille personne ; le retour d'un bail réveille déjà S3 (point 132). L'attente de l'issue d'un fournisseur ne le garde pas : l'issue (`Outcomes::give`, point 186), son déblocage (`request_service`) ou son échec, qui fait tomber le preneur, réveillent déjà S3. Un fournisseur bloqué pour toute la session ne coûte donc rien au repos. Coût : aucun au repos. Essai : `a_taker_waiting_for_a_blocked_supplier_lets_the_node_rest` (`core-L6`) : le nombre de lots de service reste fixe tant que rien ne change | §3.7 |
| 233 | (m2 ; **précise** le §9) le code `module.not_a_track_lot` entre à la ligne « codes et sujets de l'hôte des modules » du §9 et dans `codes::ALL` : le nœud S3 a reçu un lot qui n'est pas celui d'une piste. Lot : `core-L6` | §9 |
| 234 | (conformité des points 207 à 233 : conforme après retouches, cinq majeurs et douze mineurs ; précisions, versées en place) (a) **Tranche entre le point 231 (b) et les points 133 et 163 : le mode d'autorité attendu ne s'efface qu'à l'entrée en vigueur de ses graphes.** Un refus le laisse attendu, noté « attendu, compilation refusée » avec le code, et la recette suivante le reprend : le monde attend toujours son mode après un refus. (b) **Une demande défaite fait monter la génération voulue** (points 116, 227 et 231) : les points 124 et 151, qui disaient encore le contraire, sont accordés ; le raccourci compte comme recette bâtie. (c) **Le §9 est complété** : la ligne `module.status`, et la ligne « codes et sujets de l'hôte des modules », où entrent `module.recipe_not_main` et `module.not_a_track_lot` ; les lignes `module.enable` et `module.disable` disent le refus `admin` (points 49 et 226). (d) **Précise le point 225** : le dernier refus s'écrit code d'abord, génération ensuite, et `module.status` relit la génération autour du code, si bien que la paire rendue a toujours été écrite ensemble ; la tête de l'empreinte d'une capacité qui manque vient de la préparation, même quand l'internement est refusé ; pendant le jeu il ne reste que le verrou court de la boîte de faits (point 59), que le nœud S3 ne fait qu'essayer de prendre. (e) **Précise le point 224** : le codage du cinquième mot des événements est écrit (l'auteur le confirme dans la doc des sujets). (f) **Précise le point 232** : seule l'attente d'un fil d'une vie d'avant garde le drapeau de travail levé ; le retour d'un bail réveille déjà S3 (point 132). (g) **Corrige le point 207, pour le lot `journal-reveil-hote`** : un seul mot d'état, changé seulement par comparaison-échange, porte « armé », « réveilleur dehors » et « manqué » ; un écrivain réveille au plus deux fois par repos, sans attente active ; l'essai `loom` modèle ce mot seul (il ne peut pas prouver un ordre `SeqCst` entre deux adresses) ; essai de plus : `a_writer_wakes_at_most_twice_per_rest` ; `JournalError::IdleWakerAlreadySet` reçoit le champ `holder: &'static str` que le point 208 demande (à ajouter à la liste du point 217). (h) **Le bloc du point 155** déclare `HostDeclarations` et `LeftOver` ; les signatures plus anciennes des points 46 et 157 sont accordées au bloc. (i) **Lot `horloge-comptee`** (point 223 (4)) : l'option d'essai est nommée, le compte se fait par fil puisque les essais tournent en parallèle, et le lot prend par exception la ligne de dépendance d'essai de `crates/t3dd_module/Cargo.toml`. (j) Le §3.7 et `frame.md` nomment le réveil du journal par ses appels neufs (`hold_idle_waker`, puis `IdleWakerHold::set_waker`) ; le §13 dit l'écart des capacités jusqu'à `core-L6b`. **Coût** : aucun de plus ; (d) coûte une relecture atomique à `module.status`, hors image. Lots : `core-L6`, sauf (g) (`journal-reveil-hote`) et (i) (`horloge-comptee`) | §3.7, §4, §9, §13, amendement 25 points 124, 151, 207, 223 à 227, 231 à 233 |
| 235 | (corrections du second tour de relecture de `core-L6`, l'hôte ; **corrige** les points 225 (b) et 234 (d), **précise** les points 220, 222, 224, 232 et 234 (f)) (a) **Le dernier refus s'écrit sous un mot de séquence.** Le protocole « le code d'abord, la génération ensuite, la génération relue autour du code » ne garantissait pas la paire : un lecteur pouvait lire l'ancienne génération, puis le code d'un refus en cours d'écriture, puis encore l'ancienne génération ; un essai le montrait trois fois sur trois. L'écrivain, unique (`graphs_refused`, appelé par la façade avec l'hôte en `&mut`), rend le mot impair, écrit la tête du code et la génération, puis le rend pair (`Release`) ; `module.status` lit le mot (`Acquire`), la paire, une barrière `Acquire`, puis le mot encore, et relit tant qu'il est impair ou a bougé. **Coût** : quatre écritures atomiques et une barrière à un refus, jamais par image ; à la lecture, une relecture au plus pendant l'écriture ; toujours aucun verrou. (b) **Le texte d'un code de refus** : `module.status` le cherche dans les codes du domaine `module`, puis dans ceux que déclarent les commandes du registre (la liste des codes du registre n'existe pas encore), puis dans les listes de codes des graphes et des participants de `t3dd_tasks` (point 237) ; à défaut, `refused_code` est vide et `refused_code_head` porte la tête. (c) **Point 232 et 234 (f)** : seules l'attente d'un fil d'une vie d'avant et celle d'un bail encore dehors gardent le drapeau de travail : la fin d'un fil ne réveille personne, et un bail perdu ne revient jamais, si bien que le délai seul fait échouer le preneur (`module.offer_held`, point 132) ; l'attente de l'issue d'un fournisseur ne le garde pas. (d) **Point 220** : `ModuleBoard::names` et `PresentNames` sont retirés, pas rendus internes : rien ne les emploie. (e) **Point 224** : le bit « inchangé » vaut aussi pour un allumage qui finit avant que le module ait tourné (le sixième mot porte alors le code de l'échec). (f) **Point 222** : une capacité inconnue (la table des noms pleine) est rendue vide, avec sa tête, par `module.status` et `module.list`. Lot : `core-L6` | amendement 25 points 220, 222, 224, 225, 232 et 234 |
| 236 | (fin des corrections du second tour de relecture de `core-L6`, dit par son auteur de relais ; précisions, aucune règle ne change) (a) **Point 147** : la file de retour des recettes a une place par recette que l'hôte fait (deux) ; une recette rendue sans place est dite au journal, jamais perdue en silence. (b) **Point 69 et §14, `stopped_module_node_plans_nothing`** : le graphe compilé ne montre pas la présence de ses nœuds ; l'essai lit le drapeau que la recette donne à chaque nœud du module, celui que le graphe compilé partage (un `ModulePresence` cloné partage son état) ; c'est un essai unitaire de `host/board.rs`. (c) **Point 127** : `t3dd_settings::commands::MANIFEST_ORIGIN_PREFIX` (une constante de texte publique ; exceptions de `core-L6` : `crates/t3dd_settings/src/commands/catalog.rs` et `commands/mod.rs`) est public, le seul endroit du début du texte d'un défaut donné par un manifeste ; le texte d'origine de l'état initial d'un module se bâtit dessus à la compilation. (d) **Point 124** : un module installé par une passe où l'un de ses ensembles change reçoit deux avis, celui de son installation (la valeur commune que tient le registre quand il est prêté, celle que dit aussi la passe, la copie du monde à défaut ; point 238) et celui de la passe (la valeur du registre) ; le second redit la même valeur quand le registre est prêté, et il est gardé (point 238). Essai `a_set_changed_in_the_installing_pass_reaches_its_module` (`core-L6`). La question du mot de travail levé après la passe qui poste, avant l'issue, est fermée au troisième tour : le module de l'essai ne déclare aucun système, son allumage prenait le raccourci, qui réveillait le nœud S3 dans la passe même ; ce réveil est retiré (point 238 (h)). (e) **Une boîte de faits qui republie garde sa table** : `t3dd_settings` offre `FactSet::clear(&mut self)`, qui vide l'ensemble en gardant sa place (`reglages.md` amendement 22 point 14), et `take_facts` rend à chaque boîte copiée son ensemble vidé. Les noms republiés s'allouent encore, un par fait, au fil du module qui publie, jamais dans une image ni au nœud S3. Garder aussi les noms d'une publication à l'autre demanderait un autre rangement et une mesure : ce n'est pas pris ici. Lot : `core-L6`, corrections du troisième tour ; essai `a_box_that_republishes_keeps_its_room` (la seconde publication des mêmes faits n'alloue pas la table de la boîte) ; exception de fichier : `crates/t3dd_settings/src/fact.rs`. **Coût** : aucun ; le (e) retire la croissance de la table à chaque republication | §3.7, §4, §14, points 69, 124, 127 et 147 |
| 237 | (troisième tour de relecture de `core-L6`, zones 1 à 3 ; précise le point 235 (b)) (a) **Le texte d'un code de refus des graphes** : le code d'un vrai refus de graphes vient le plus souvent de l'ordonnanceur. `module.status` cherche donc aussi son texte dans les deux listes de codes de `t3dd_tasks` que la crate des modules lit déjà (`t3dd_tasks::graph_codes::ALL` et `t3dd_tasks::codes::ALL`), après celles du domaine `module` et des commandes ; sans cela, `refused_code` restait vide et le mainteneur ne voyait pas pourquoi ses graphes étaient refusés. Les listes du cadre et de l'ECS s'ajoutent avec la façade (`core-L7b`), qui appelle `graphs_refused`. Coût : un parcours de deux listes de plus, à la commande seulement, jamais par image. Essai : `a_refusal_by_the_scheduler_is_said_in_full` (`core-L6`). (b) **Trois défauts moyens de l'hôte sont des fautes du code, que le design ne change pas** : au lancement, l'attente des préparations ne décompte que les résultats de la préparation en cours ; à l'installation, un module reçoit la valeur que tient le registre quand il est prêté, la copie du monde à défaut ; le tableau et les recettes ne se tiennent pas l'un l'autre, et un hôte lâché rend tout. Leurs essais et ce qu'ils font dire au §4 sont versés avec le compte rendu de leurs corrections. Lot : `core-L6` | §3.7, point 235 |
| 238 | (troisième tour de relecture de `core-L6`, la part de l'hôte ; **précise** les points 124, 147, 224, 227, 232 et 236 (d)) Ce que les corrections de l'hôte fixent. (a) **Au lancement, l'attente d'un rang ne décompte que les issues des préparations en cours de ce rang** : le résultat « interrompu » d'un travail que l'ordonnanceur a refusé tombe sans un mot. Avant, il était décompté, et le lancement abandonnait un module à moitié préparé quand l'ordonnanceur en refusait un autre du même rang. Essai : `a_launch_refusal_waits_for_the_preparations_already_posted`. (b) **L'avis de l'installation dit la valeur du registre** (la valeur commune, celle que disent aussi les avis des passes) quand le registre est prêté, la copie du monde à défaut : un réglage changé pendant qu'un module se prépare lui parvient, même jeu en pause. Le second avis de la même passe (point 236 (d)) redit alors la même valeur ; il est gardé : le sauter coûterait une comparaison à chaque avis pour épargner un appel au module à cette seule coïncidence. Essai : `a_set_changed_while_its_module_prepares_reaches_it_at_install`. (c) **Le lâcher de l'hôte vide les deux files de recettes du tableau**, et une recette rendue après ce lâcher tombe à son retour ; une recette dehors au lâcher garde le tableau jusqu'à sa propre chute. Avant, lancer puis arrêter une session laissait le tableau en mémoire. Une référence faible n'est pas retenue : elle ferait refuser la compilation d'une recette dont l'hôte est lâché, ce que le point 69 permet. Coût en jeu : aucun. Essais : `a_host_dropped_after_a_recipe_given_back_gives_its_board_back`, `a_recipe_given_back_after_its_host_dropped_gives_the_board_back`. (d) **Des graphes dits en vigueur ne réveillent le nœud S3 que pour un module préparé qui les attend** ; un module en préparation est réveillé par son issue, un module éteint et demandé par sa demande, un module bloqué par sa demande de service. Un refus des graphes réveille le nœud S3 dès qu'il fait échouer un allumage qui attend ses graphes, préparé ou en préparation (la génération voulue monte) ; un refus qui ne fait rien échouer ne réveille pas : rien ne l'attend. Coût, avec (e) : un allumage ordinaire passe de 3 lots de service à 2. Essai : `an_ordinary_switch_on_runs_two_lots`. (e) **Une recette rendue ne réveille le nœud S3 que s'il en attend une**, les deux étant dehors (point 147) . Essai : `a_recipe_given_back_while_one_is_due_wakes_the_node`. (h) **Le raccourci ne réveille plus le nœud S3** (point 227) : `switch_on`, qui suit dans la même passe, lit la génération en vigueur déjà montée, et une part du lot épuisée réveille déjà d'elle-même ; une demande aussitôt défaite passe de 2 lots à 1. C'était le réveil de trop du point 236 (d). Essai : `a_switch_undone_by_the_shortcut_runs_one_lot`. (f) **Une recette est en vol quand elle est bâtie et n'est ni entrée en vigueur ni refusée** (point 227) : un refus qui ne fait rien échouer ne laisse aucune recette en vol ; comparer des générations ne le voyait pas. Les graphes d'une génération plus neuve, en vigueur ou refusés, la font atterrir aussi. Essai : `a_refusal_that_fails_nothing_leaves_no_recipe_in_flight`. (g) **Un allumage refusé au lancement garde le code du refus lui-même** dans le changement enregistré et dans `module.stopped` (point 224), quelle que soit la longueur du nom du module ; `prepare_all` rend `module.step_failed`. En marche de même : une préparation refusée (le travail refusé par l'ordonnanceur, les numéros de vie épuisés du point 184 (a), la nouvelle préparation d'un module bloqué) fait échouer l'allumage avec le code du refus lui-même, dans `module.start_failed`, le changement enregistré, `module.stopped` et le journal ; seul `prepare_all` rend l'enveloppe `module.step_failed`. Essais : `a_launch_refusal_says_the_code_of_the_scheduler`, et `a_refused_preparation_job_leaves_no_stray_outcome`, qui lit le code de l'ordonnanceur. Lot : `core-L6` | §3.7, points 124, 147, 224, 227, 232, 236 |
| 239 | (conformité des points 237 et 238 : à reprendre, aucun bloquant) Ce qu'elle accorde, en place : (a) **en marche aussi, un allumage refusé garde le code du refus lui-même** (point 238 (g)) : le choix contraire contredisait le point 184 (a) et perdait la cause sur un chemin réel, `module.enable` pendant que la table des travaux de l'ordonnanceur est pleine ; (b) **l'avis de l'installation dit la valeur commune du registre**, celle que disent tous les autres avis (points 236 (d) et 238 (b)) : la valeur de la piste aurait été écrasée par le second avis de la passe pour un ensemble qui a des champs par monde ; (c) **le raccourci ne réveille plus le nœud S3** (point 238 (h)) : c'était le réveil de trop que cherchait la question ouverte du point 236 (d), fermée ; (d) un refus des graphes ne réveille que s'il fait échouer un allumage (point 238 (d)) ; (e) le point 227 dit ce qu'est une recette en vol ; (f) deux corrections du tour écrites au corps : `module.describe` dit la dernière cause même quand l'historique l'a perdue, et l'empreinte d'un fait lu est un hachage rapide de 64 bits ; (g) les essais des points 237 et 238 nommés et rattachés au lot. Deux retouches de code en découlent, (a) et (b). Lot : `core-L6` | points 184, 227, 236, 237, 238 |
| 240 | (premier tour de relecture d'`essai-repos-service` : le correctif suit le point 206, mais l'essai pouvait encore rougir par deux autres portes ; **précise** les points 205 et 206) (a) **L'essai prend lui-même le réveil du journal avant de lancer son hôte**, avec un réveil qui ne fait rien (`t3dd_journal::set_idle_waker(Waker::noop().clone())`). Le défaut, introduit par le vidage du point 206 : quand l'essai lance le premier hôte du processus, son vidage efface la trace d'un réveil du journal en route, et il lit la boucle au repos alors qu'elle va jouer un lot (« 2 lots, 0 sleeps »). Regarder de nouveau que la boucle dort et que ses comptes n'ont pas bougé ne le ferme pas : le réveil en route n'est qu'une marque de la boucle, qui dort encore tant que son fil n'a pas repris la main. Si un hôte d'avant tient déjà le réveil, la pose est refusée, et le résultat est le même : le journal ne réveille jamais cette boucle, et aucun réveil ne peut être en route quand l'essai lit le repos. L'essai attend toujours un fait, jamais un délai, et voit toujours une boucle qui tourne à vide et un lot de trop par réveil. Une boucle réveillée par le journal reste couverte par `a_record_wakes_the_loop_asleep_and_is_drained_off_its_lots`. Avec le point 205, cette pose ferait refuser le lancement de l'hôte : `journal-reveil-hote` la retire en rendant à l'essai sa forme d'avant. Lot : `essai-repos-service`. (b) **Ce qui reste, pour `journal-reveil-hote`** : un enregistrement écrit par un autre fil entre la fin d'un lot et la mise en sommeil fait jouer à la boucle un second lot sans sommeil compté, par son dernier regard avant de dormir ; l'essai lit « 2 lots, 1 sleeps », comme un vrai lot de trop, et ne peut pas les distinguer seul. La boucle compte donc, à côté de ses lots et de ses sommeils, `journal_lots` (les lots joués sans sommeil parce que des enregistrements attendaient sans vidage posé) et `drains_posted` (les vidages qu'elle a posés) ; l'essai tient alors deux règles, `lots <= sleeps + journal_lots` et `journal_lots <= drains_posted`, qui font toujours échouer une boucle qui tourne à vide ou qui joue un lot de trop par réveil. Coût attendu : une addition par lot joué pour le journal et une par vidage posé, sur le fil de la boucle de service, jamais dans une image ; l'auteur du lot le compte. Et un essai de plus : une boucle du second hôte du processus qui s'endort en laissant ses propres enregistrements en attente est vue (plus aucun essai ne le couvre depuis le point 206) ; et l'essai remis à sa forme d'avant voit de nouveau une boucle réveillée par le journal revenir au repos, au plus un lot par sommeil, sans se réveiller elle-même par ses propres enregistrements (second tour d'`essai-repos-service`, T2). Lot : `journal-reveil-hote` | points 205, 206, §12 |
| 241 | (quatrième tour de relecture de `core-L6`, en trois zones : les trois défauts moyens du troisième tour sont fermés sur tous les chemins refaits, aucun réveil du nœud S3 ne manque, aucun résultat faux ni coût en régime ; restent trois lâchers hors de l'abri d'une panique, des cas de commandes que le design ne disait pas, et des essais ; **précise** les points 124, 230, 238 et 239) (a) **Toute valeur faite par le code d'un module et lâchée par l'hôte l'est à l'abri d'une panique, qu'elle ait été installée ou non** : un `Drop` qui panique ne fait jamais tomber l'hôte ni sortir une panique du nœud S3. Cela vaut pour ce que le troisième tour a mis à l'abri (une issue périmée ou annulée, un allumage annulé, un lancement échoué) et pour les trois lâchers que le quatrième tour a trouvés dehors : les offres d'un module quand sa vie finit ; la valeur rendue par `install` quand l'installation est refusée parce que le module garde une capacité non déclarée ; ce qu'un module bloqué avait gardé, quand sa nouvelle préparation est refusée (pas d'ordonnanceur, table des travaux pleine : le travail lâché par l'ordonnanceur compris). Le lâcher de l'hôte lui-même, quand il tombe sans son arrêt, met à l'abri de la même façon les valeurs des modules qu'il tient encore, dans l'ordre inverse du tri (point 248) ; sont aussi à l'abri le contexte d'une préparation lâché dans son travail, une issue sans place dans la file et les issues jamais prises, au lâcher de leur file (point 250). (b) **Un dépendant dont le vidage panique dans le même vidage que le module qu'il requiert** est démoli pour sa propre panique (`module.panicked`, sans son `stop`), avant ce module ; chaque panique est comptée. Essai : `a_panicking_trim_makes_its_module_absent_at_once` (la panique du dépendant dite `module.panicked`, son `stop` jamais appelé, deux échecs comptés). (c) **Tout allumage qui échoue ou est annulé est dit par `module.start_failed`, au lancement comme en marche** (au lancement, avec l'invocation 0) : un travail de préparation refusé par l'ordonnanceur au lancement le dit, avec le code du refus (il ne le disait pas : le module n'était pas encore marqué en démarrage) ; un lancement qui échoue annule l'allumage de chaque module qu'il avait commencé, bloqué à un rang plus tôt ou préparé et pas encore installé, et chacun le dit de la même façon : `module.start_failed` avec le code `module.start_cancelled` et la cause « démarrage de l'hôte », un changement enregistré, ce qu'il gardait lâché à l'abri (a), sa vie finie (un module préparé était éteint en silence) ; ces annulations se font dans l'ordre inverse du tri (§3.7, étape 4), si bien qu'un dépendant est annulé pour lui-même avant son requis, jamais par un requis tombé ; le module dont l'échec fait échouer le lancement dit son propre code. L'arrêt de l'hôte enregistre, pour un module dont la préparation a échoué pendant qu'elle tournait, cette fin-là plutôt que l'arrêt, et dit ce que l'issue aurait dit (point 244). (d) **`module.enable` sur un module dont l'allumage est tombé et dont la préparation tourne encore** (il est encore dit en démarrage, il n'est plus demandé allumé : des graphes refusés, un requis tombé) **suit le point 124 (3)** : la commande répondait « rien à allumer » sans erreur, et la demande ne faisait rien. Le module est retenu comme tout module redemandé allumé pendant sa préparation (son octet dit encore en démarrage ; un module que l'hôte éteint lui-même n'est pas retenu, point 245) ; aucune seconde préparation n'est postée ; à l'issue, la demande de ce moment décide : demandé allumé, la cause gardée de sa chute est effacée et l'allumage reprend avec cette préparation, sous l'invocation de la nouvelle demande (sans cet effacement la vieille cause serait reprise : le chemin que le troisième tour avait jugé sans existence devient réel) ; si la cause de la chute tient toujours, il échoue de nouveau par son propre chemin, avec son propre code. (e) **`module.disable` sur ce même module suit le point 124 (1)** : la commande reste acceptée, et à l'issue un `module.stopped` porte l'invocation de l'extinction, avec « n'avait pas tourné » ; aucun second `module.start_failed` n'est dit pour l'allumage tombé (il l'a été à la chute), un allumage demandé depuis la chute est dit annulé avant (point 244), et la fin enregistrée reste celle de la chute ; pareil quand il est retenu comme dépendant par un `cascade`. Avant, l'invocation de la commande n'était portée par aucun `module.stopped`. (f) **Un travail de préparation refusé en marche réveille le nœud S3 comme toute issue (point 243)** : l'allumage a déjà échoué dans la même passe, avec le code du refus (point 239 (a)), et l'issue « interrompu » du travail lâché n'apprend rien. Coût : un lot de service de plus par refus, qui jette cette issue sans un mot (une lecture d'horloge et les tours des modules). Au lancement, cette issue réveille l'attente d'un rang, qui ne la compte pas (point 238 (a)). (g) **Le manuel dit ce que le code fait** : un réglage qui a une valeur par monde arrive au module avec sa valeur commune, à l'installation comme aux avis suivants (point 239 (b)). Noté, sans chemin réel avant la façade : sans registre prêté, l'installation lit la copie du monde. La valeur à dire à un module quand son monde a la sienne reste une question ouverte (`docs/plan/ETAT.md`). (h) **Les essais ne recopient pas les bornes de `module.thread_stop_grace_ms`** (1 et 600 000) : ils les lisent de la déclaration du réglage, par la réflexion (`Reflect::type_desc`, le champ `thread_stop_grace_ms`, sa `range`) ; Essais (chacun avec sa faute posée) : pour (a), un par lâcher, avec une valeur dont le `Drop` panique, l'hôte reste debout et les autres modules tournent : `an_offer_whose_drop_panics_leaves_the_host_up`, `a_withheld_value_whose_drop_panics_leaves_the_host_up`, `kept_inputs_dropped_at_a_refused_job_leave_the_host_up` (faute : le lâcher hors de l'abri), et ceux du troisième tour, `a_drop_that_panics_at_an_outcome_is_caught`, `a_drop_that_panics_at_a_switch_on_cancelled_is_caught`, `a_drop_that_panics_at_a_failed_launch_is_caught` ; pour la fin gardée à l'arrêt de l'hôte, `the_stop_of_the_host_records_the_failure_kept_for_a_preparation` ; pour le module bloqué au lancement, `a_failed_launch_says_every_start_it_cancels`, qui joue aussi ce cas ; pour (c), `a_launch_refusal_says_the_code_of_the_scheduler` (étendu à `module.start_failed`, même cas) et `a_failed_launch_says_every_start_it_cancels` ; pour (d), `enable_while_a_failed_start_ends_is_played_at_its_outcome` et `a_start_taken_again_forgets_the_cause_of_its_fall` ; pour (e), `disable_while_a_failed_start_ends_says_its_stop` ; pour (f), `a_job_refused_in_play_drops_its_outcome_in_one_quiet_lot` (point 243). Lot : `core-L6` | points 184, 238, 239, §3.7, §12 |
| 242 | (conformité du point 241 : des écarts, aucun bloquant) Ce qu'elle accorde, en place : (a) **`module.enable` et `module.disable` sur un allumage tombé qui finit sa préparation suivent le point 124**, qui le disait déjà par sa portée générale : la demande d'allumage est gardée et jouée à l'issue, l'extinction est dite par un `module.stopped` qui porte son invocation ; le point 241 avait d'abord écrit un refus à rappeler pour la première et aucun effet pour la seconde : deux règles contraires sur les mêmes commandes, retirées ; (b) **un lancement qui échoue annule les allumages qu'il avait commencés dans l'ordre inverse du tri**, si bien que chacun dit sa propre annulation et jamais un requis tombé ; (c) **l'issue d'un travail de préparation refusé réveille comme toute issue (point 243)** : l'attente d'un rang ne compte pas ces issues ; (d) le lâcher de l'hôte sans son arrêt est mis à l'abri d'une panique lui aussi ; (e) les bornes du délai d'arrêt d'un fil se lisent par la réflexion, sans constante de repli ; (f) les essais du troisième tour et celui du (b) du point 241 sont nommés. Lot : `core-L6` | points 124, 238, 241 |
| 243 | (cinquième tour de relecture de `core-L6`, zone A, G-1 ; **remplace** le point 241 (f) et le point 242 (c)) **Toute issue de préparation réveille qui l'attend, celle d'un travail refusé comprise.** Le défaut : la marque partagée `handing` valait la vie postée pendant tout `spawn_job` ; or l'ordonnanceur met un travail accepté en file avant de rendre la main (`start`, dans `spawn_job`), si bien qu'un ouvrier peut le jouer jusqu'au bout et rendre son issue pendant que la marque tient encore : une préparation qui échoue ou se dit bloquée tout de suite poussait son issue sans réveil. En marche, le module restait en démarrage jusqu'au prochain réveil venu d'ailleurs (au repos : jamais) ; au lancement, l'attente d'un rang trouvait la file vide, dormait, et personne ne la réveillait. **La règle** : `Outcomes::give` pousse l'issue, puis lève le travail du nœud S3 et réveille l'attente du lancement, toujours, sans exception ; la marque `handing` disparaît. L'issue d'un travail refusé n'est pas celle de la préparation en cours (sa vie a échoué dans la passe même, et un numéro de vie ne sert jamais deux fois, point 186) : la passe que son réveil demande la jette sans un mot, d'une comparaison (point 229) ; l'attente d'un rang ne la compte pas (point 238 (a)). **La preuve, entrelacement par entrelacement** : en marche, la poussée précède le `fetch_or` du mot de demande (écriture qui publie) ; ou bien ce `fetch_or` précède la lecture du mot au début d'une passe, qui le voit et voit donc la poussée avant de vider la file ; ou bien il tombe pendant une passe déjà commencée, et le mot relevé appelle un lot de plus ; ou bien le mot était déjà levé, et le `fetch_and` qui le baisse lit ce `fetch_or` ou un plus tardif, donc voit la poussée. C'est le chemin de tout autre réveil du nœud S3 ; rien de neuf n'est à prouver. Au lancement, la boucle de l'hôte est « prendre, sinon dormir, puis reprendre » ; la poussée précède `unpark` ; `unpark` rend le jeton disponible, si bien qu'un `park` qui suit rend la main aussitôt, et `unpark` se synchronise avec le retour de `park` (documentation de `std::thread::park`, partie « Memory Ordering ») : quel que soit l'ordre entre la prise vide et la poussée, la reprise qui suit voit l'issue ; un réveil sans raison ne fait que relancer la boucle. Le travail refusé au lancement donne son issue sur le fil de l'hôte, dans `spawn_job` : il se réveille lui-même, et le tour de boucle suivant la prend sans la compter. **Voies écartées** : (A) une variable propre au fil autour de `spawn_job` est juste, mais sa preuve repose sur un détail que `ordonnanceur.md` ne promet pas (que `spawn_job` ne lâche aucun autre travail et ne joue aucun pas sur ce fil), et elle coûte encore deux écritures par allumage ; (B) ne faire taire que le lâcher d'un travail jamais joué laisse un blocage réel : l'ordonnanceur qui s'arrête sur un autre fil lâche le travail accepté pendant que la marque tient encore, et l'attente du lancement dort pour toujours ; (C) rendre le travail refusé dans l'erreur de `spawn_job` change la signature publique de `t3dd_tasks` (une demande à `ordonnanceur.md`), et l'hôte ne pourrait pas le désarmer sans le retrouver sous son type (`Any` comme super-trait de `SteppedJob`, la conversion de Rust 1.86) ou sans une allocation : deux crates pour un lot par refus. **Coût** d'une issue ordinaire (une préparation qui réussit), compté : avant, deux écritures atomiques au poste et une lecture atomique avec une comparaison à l'issue ; après, aucune. Un refus en marche : un lot de service de plus, qui fait une lecture d'horloge, les tours des modules sans rien faire, une prise dans la file, une comparaison et le lâcher d'une issue sans allocation ; il ne vient qu'à un refus (ordonnanceur qui s'arrête, réserve des travaux pleine, aucun ouvrier pour un travail qui bloque), lequel fait déjà échouer un allumage, écrit au journal et dit un événement ; ce lot passe dans la part du lot de service, et rien ne change au repos ni pendant une image. Au lancement : un tour de boucle de plus. Aucun verrou, aucune allocation, aucun `unsafe`, aucune valeur. **Essais** : `a_job_refused_in_play_drops_its_outcome_in_one_quiet_lot` (remplace `a_job_refused_in_play_wakes_no_lot_more`) : la passe du refus compte un échec et laisse le travail levé ; la passe suivante n'échoue rien, ne dit aucun événement, ne touche pas l'historique ; ensuite le nœud S3 se repose (fautes posées : le réveil retiré, la première attente échoue ; la comparaison de vie retirée de `take_outcome`, un second échec est dit). `host::a_refused_preparation_job_leaves_no_stray_outcome` reprend ses deux passes par allumage, comme avant le quatrième tour. Aucun essai ne force la course de G-1 : la règle la retire du code, la preuve est la lecture. Remplacer « **Un travail de préparation refusé en marche ne réveille pas le nœud S3** » par « **Un travail de préparation refusé en marche réveille le nœud S3 comme toute issue (point 243)** ». Remplacer « Coût, avant : un lot de service de plus par refus (une lecture d'horloge et un tour des modules) ; après : aucun. » par « Coût : un lot de service de plus par refus, qui jette cette issue sans un mot (une lecture d'horloge et les tours des modules). ». Remplacer « Au lancement non plus : l'attente d'un rang ne compte pas ces issues (point 238 (a)), et le premier lot joue de toute façon. » par « Au lancement, cette issue réveille l'attente d'un rang, qui ne la compte pas (point 238 (a)). ». Remplacer « pour (f), `a_job_refused_in_play_wakes_no_lot_more` (le compte des lots de service, exact par construction) » par « pour (f), `a_job_refused_in_play_drops_its_outcome_in_one_quiet_lot` (point 243) ». Remplacer « **l'issue d'un travail de préparation refusé ne réveille pas le nœud S3, au lancement non plus** » par « **l'issue d'un travail de préparation refusé réveille comme toute issue (point 243)** ». Lot : `core-L6` | points 186, 229, 238 (a), 241 (f), 242 (c), §3.7 |
| 244 | (zone A, F-2 ; **précise** le point 241 (c) et (e)) **Un allumage demandé depuis la chute reçoit son propre code, « annulé », à l'issue comme à l'arrêt de l'hôte.** Le défaut : un module tombé pendant sa préparation (chute à l'invocation 31, `module.start_failed(31, graphs_refused)` dit), rallumé (34) puis éteint (35) avant l'issue, ou l'hôte arrêté entre-temps : le code disait `module.start_failed(34, graphs_refused)`, la cause de la vieille chute. **La règle** : la fin d'une préparation qui n'est plus voulue est une seule fonction de l'hôte, appelée par l'issue d'un module qui n'est plus demandé allumé et par le bras « en préparation » de l'arrêt de l'hôte. Quand une chute est gardée : (1) un allumage en attente (il a forcément été demandé après la chute, puisque la chute a pris le sien) est pris et dit annulé, `module.start_failed` avec son invocation et `module.start_cancelled` ; (2) la chute est enregistrée, sa cause et son code, comme aujourd'hui, sans second `module.start_failed` ; (3) une extinction en attente est dite faite par son invocation, « n'avait pas tourné » (point 241 (e)). Sans chute gardée, rien ne change : la cause est celle de l'extinction en attente, ou à défaut celle de la fin (à l'arrêt de l'hôte, la sienne), avec `module.start_cancelled`. **Ordre exact des événements.** Suite 1 (31 tombe, 34 rallume, 35 éteint, puis l'issue) : à la chute, `module.start_failed` (31, `module.graphs_refused`) ; à l'issue, `module.start_failed` (34, `module.start_cancelled`), puis `module.stopped` (invocation 0, cause échec, inchangé, `module.graphs_refused`) qui est la fin enregistrée, puis `module.stopped` (35, cause commande, inchangé, sans code). Suite 2 (31 tombe, 34 rallume, puis l'hôte s'arrête avant l'issue) : `module.start_failed` (34, `module.start_cancelled`), puis `module.stopped` (0, échec, inchangé, `module.graphs_refused`) ; avec 35 en plus, `module.stopped` (35, commande, inchangé) en dernier ; l'issue qui arrive ensuite tombe sans un mot. Voie écartée : effacer la chute dès qu'une passe voit le module redemandé, car la chute ne serait alors jamais enregistrée, ce qui contredit le point 241 (e). Coût : une lecture atomique de plus à l'issue d'un module tombé ; rien d'autre. Essais : `enable_then_disable_while_a_failed_start_ends_says_the_start_cancelled` (suite 1 : les quatre événements dans cet ordre, l'historique finit sur la chute ; faute posée : le code de la chute pour l'allumage 34) ; `the_stop_of_the_host_says_a_start_asked_after_a_fall_cancelled` (suite 2, avec et sans 35 ; même faute). Remplacer « aucun second `module.start_failed` n'est dit (il l'a été à la chute) et la fin enregistrée reste celle de la chute » par « aucun second `module.start_failed` n'est dit pour l'allumage tombé (il l'a été à la chute), un allumage demandé depuis la chute est dit annulé avant (point 244), et la fin enregistrée reste celle de la chute ». Remplacer « L'arrêt de l'hôte enregistre, pour un module dont la préparation a échoué pendant qu'elle tournait, cette fin-là plutôt que l'arrêt. » par « L'arrêt de l'hôte enregistre, pour un module dont la préparation a échoué pendant qu'elle tournait, cette fin-là plutôt que l'arrêt, et dit ce que l'issue aurait dit (point 244). ». Lot : `core-L6` | points 124 (1), 241 (c), 241 (e) |
| 245 | (zone A, F-3 ; **précise** le point 241 (d) et le §3.7, Allumer et éteindre pendant le jeu) **`module.enable` retient un module éteint ou qu'une commande éteint, et en plus un seul cas : un module qui se dit encore en démarrage et n'est plus demandé allumé (sa chute pendant sa préparation).** Le défaut : le filtre du quatrième tour retenait tout module qui n'était plus demandé allumé, quel que soit son octet ; il prenait donc un module que l'hôte éteint lui-même (arrêt de l'hôte, dépendants d'un module tombé, module qui a paniqué : la demande retirée, l'octet encore « allumé » pendant tout son `stop`) ; l'enregistrement de l'arrêt remettait ensuite l'octet à « éteint » sous la demande d'allumage : le module se disait éteint pendant sa nouvelle préparation, et une seconde commande écrasait l'invocation de la première, qui ne recevait jamais de réponse. **La règle** : retenu si l'octet dit éteint ou en extinction ; ou s'il dit en démarrage et que le module n'est plus demandé allumé. Un octet « allumé » ou « bloqué » n'est jamais retenu. **Pendant qu'un module s'éteint** : par une commande, son octet dit « en extinction », il est retenu et l'extinction est dite annulée (point 124 (2)) ; par l'hôte lui-même, il se dit encore allumé jusqu'à la fin de son `stop`, et `module.enable` répond comme pour un module allumé : rien à allumer, sans erreur. C'est ce que disait le design avant ce lot (§3.7 : la commande allume le module « et ceux qu'il requiert et qui sont éteints ») ; la réponse dit l'état lu à cet instant, et le `module.stopped` qui suit dit la fin. Un module tombé pendant la nouvelle préparation d'un module bloqué se dit encore bloqué jusqu'à son issue : la commande répond comme pour un module bloqué. Pour que la signature « en démarrage, plus demandé » n'appartienne qu'à une chute pendant une préparation, point 246 fixe l'ordre des écritures de `fail_start`. Coût : celui d'aujourd'hui (une lecture de l'octet par module, plus une lecture de la demande quand l'octet dit en démarrage). Essai : `enable_while_the_host_stops_a_module_switches_nothing_on` : un requis dont le vidage panique ; son dépendant arrêté par l'hôte, son `stop` tenu par un loquet ; pendant ce `stop`, un autre fil envoie `module.enable` du dépendant : zéro module retenu ; après la passe, le dépendant est éteint, pas demandé, aucun allumage en attente ; puis `module.enable` le rallume et `module.started` porte son invocation (faute posée : le filtre du quatrième tour ; la commande retient le dépendant et l'essai échoue). Remplacer « Le module est retenu comme tout module redemandé allumé pendant sa préparation ; » par « Le module est retenu comme tout module redemandé allumé pendant sa préparation (son octet dit encore en démarrage ; un module que l'hôte éteint lui-même n'est pas retenu, point 245) ; ». Lot : `core-L6` | points 124, 241 (d), §3.7 |
| 246 | (zone A, F-4, et la même course plus large trouvée en refaisant la preuve ; **précise** le point 241 (d)) **`fail_start` prend l'allumage en attente avant de toucher à ce qu'une commande lit, et n'écrit l'octet qu'une fois.** Le défaut : `fail_start` retirait la demande, puis prenait l'invocation ; une commande arrivée entre les deux (deux instructions dans le cas d'une préparation qui tombe ; toute la fin de vie du module, bien plus large, pour un module préparé, bloqué ou en attente, entre l'octet passé à « éteint » et la prise) se faisait voler son invocation : dite échouée, alors que le module repartait ensuite sous l'invocation 0. **La règle**, dans cet ordre : (1) l'allumage en attente est pris, s'il est à dire ; (2) pour un module qui n'est pas en préparation, l'octet passe à « éteint » ; (3) la demande est retirée ; (4) le reste (fin de vie, `module.start_failed` avec l'invocation prise en (1), enregistrement, dépendants). L'enregistrement d'un allumage qui n'a pas tourné (« inchangé ») n'écrit plus l'octet : `record_change` ne l'écrit que pour un vrai changement d'état. **La preuve**, pour un module encore demandé allumé quand il échoue (une chute, un refus, un lancement annulé, une attente dépassée ; le cas d'un module déjà plus demandé est point 251) : avant (2) ou (3), le module n'est retenu par aucune commande (son octet dit en démarrage ou bloqué et il est demandé allumé, point 245) ; une commande ne le retient qu'en lisant l'écriture de (2) ou celle de (3), qui suivent la prise (1) dans le fil de l'hôte et sont publiées : tout ce qu'elle écrit vient donc après la prise, qui ne peut pas voir son invocation ; et rien de ce que l'hôte écrit ensuite ne recouvre l'octet ou la demande qu'elle a posés. Si la commande écrit sa demande avant le retrait (3), le module reste éteint avec un allumage en attente, que la passe suivante dit annulé (`module.start_failed`, `module.start_cancelled`) ; sinon il est redemandé et la passe suivante le prépare, et `module.started` porte l'invocation de la commande. Les deux suites sont justes. Voie écartée : la demande et l'invocation dans un seul mot atomique, que l'ordre rend inutile ici (point 251 dit où ce mot servirait). Coût : aucun ; les mêmes écritures dans un autre ordre, et une écriture de l'octet en moins. Essai : aucun ne force une course de deux instructions ; la preuve est la lecture. Lot : `core-L6` | points 124, 241 (d) |
| 247 | (trouvé en refaisant F-2 ; **précise** l'arrêt de l'hôte, §3.7) **À l'arrêt de l'hôte, toute commande en attente reçoit sa réponse.** Le défaut : `stop_all` ne regarde ni l'extinction en attente d'un module allumé, préparé ou bloqué, ni un module éteint qui attend (demandé allumé, en attente d'un fil ou d'une offre d'une vie d'avant ; ou allumé puis éteint avant toute passe) : ces invocations n'ont jamais de réponse. **La règle**, module par module dans l'ordre inverse du tri : une extinction en attente est prise et donne la cause de la fin (son `module.stopped` porte son invocation) ; à défaut, la cause est celle de l'arrêt de l'hôte ; un module allumé s'arrête avec elle ; un module préparé ou bloqué échoue avec elle et `module.start_cancelled` (son allumage en attente est dit annulé, comme aujourd'hui) ; un module en préparation suit point 244 ; un module éteint avec un allumage ou une extinction en attente est traité comme le fait une passe (`switch_off`, bras « éteint, plus demandé ») : l'allumage dit annulé, l'extinction dite faite, la demande retirée, l'octet à « éteint ». Coût : deux lectures atomiques par module, à l'arrêt de l'hôte seulement. Essai : `the_stop_of_the_host_answers_every_switch_asked` : un module qui attend le fil d'une vie d'avant (demandé par 61) et un module allumé éteint par 62 après la dernière passe ; l'arrêt de l'hôte dit `module.start_failed` (61, `module.start_cancelled`) et `module.stopped` (62) ; faute posée : le bras « éteint » sans rien, aucun événement pour 61. Lot : `core-L6` | §3.7, points 73, 122 |
| 248 | (zone A, F-5, N-1, N-2 ; **précise** le point 241 (a) et le point 242 (d)) **Le lâcher de l'hôte.** (a) Il lâche les valeurs des modules dans l'ordre inverse du tri, comme tout démontage : un dépendant avant ce qu'il requiert. (b) **Il ne les oublie jamais, même pendant une autre panique** : depuis Rust 1.71, une panique rattrapée par `catch_unwind` à l'intérieur d'un `Drop` qui tourne pendant un déroulement n'arrête plus le processus (seule une panique qui sort de ce `Drop` le fait) ; le projet est en 1.100 et le jeu livré se déroule (`game-release`, `panic = "unwind"`). `drop_caught` suffit donc ; oublier les valeurs (`mem::forget`) priverait chaque module de son lâcher (fichiers vidés, ressources fermées) à chaque panique, pour un cas qui ne tue plus le processus. L'essai `a_host_dropped_without_its_stop_catches_a_drop_that_panics` rend donc son échec normalement, même si son assertion tombe avant le lâcher de l'hôte. (c) N-2 n'appelle pas de règle neuve : le point 241 (a) le couvre déjà (toute valeur faite par un module et lâchée par l'hôte l'est à l'abri) ; c'est le code de `prepare_again` qui doit vérifier la phase avant de la remplacer. Coût : aucun. Essai : `a_host_dropped_without_its_stop_drops_dependents_first` (deux modules, le dépendant et son requis, dont les lâchers notent leur ordre ; faute posée : l'ordre du tri). Lot : `core-L6` | points 241 (a), 242 (d), §3.16 |
| 249 | (cinquième tour de relecture de `core-L6`, zone A ; règle 3 du projet, tout se lit) **Une panique rattrapée dans un lâcher se compte et se dit.** Le défaut : `drop_caught` avalait la panique ; le mainteneur ne la voyait nulle part. **La règle** : `drop_caught` reçoit les comptes de l'hôte et le nom du module ; dans la branche de la panique seulement, il ajoute un au compte `drop_panicked` de `module.status` et écrit une ligne d'erreur au journal, canal `module`, étiquetée `module.drop_panicked`, qui nomme le module (le nom vient de l'entrée de la place pour une issue de la file). Le code `module.drop_panicked` est déclaré avec ceux du domaine, dans `codes::ALL`. Coût hors de la panique : rien (le compte et la ligne sont dans la branche d'erreur de `catch_unwind`, que l'on payait déjà ; un nom en plus en argument). Essais : chaque essai de `drop_panics.rs` lit aussi `module.status` et y trouve `drop_panicked` égal au nombre de paniques posées, et la ligne au journal (faute posée : le compte retiré). Remplacer « de `module.host_not_lent` et de `module.service_overran` ; la longueur de la liste d'attente des fils » par « de `module.host_not_lent`, de `module.service_overran` et de `module.drop_panicked` (point 249) ; la longueur de la liste d'attente des fils ». Remplacer « `module.service_overran`, `module.earlier_thread_alive`, » par « `module.service_overran`, `module.drop_panicked` (point 249), `module.earlier_thread_alive`, ». Lot : `core-L6` | points 126, 241 (a), §9 |
| 250 | (zone A, constats à accorder ; compte rendu de l'auteur, amendements 3 et 4) **Le design dit ce que le code juste fait.** (a) Sont aussi lâchés à l'abri, en plus des lâchers du point 241 (a) : le contexte d'une préparation, lâché dans son travail (ce que le module gardait sans le reprendre, ce qu'une préparation ratée offrait) ; une issue qui ne trouve pas de place dans la file ; les issues jamais prises, au lâcher de leur file. (b) Le refus au lancement est joué par `a_launch_refusal_says_the_code_of_the_scheduler`, étendu à `module.start_failed` : même cas, même refus, deux événements ; et le module bloqué au lancement par `a_failed_launch_says_every_start_it_cancels`, qui remplace `launch_blocked.rs`. (c) Le manuel dit, après « the engine goes on » : « A value of yours whose drop panics as the host drops it is caught the same way: it is counted in `module.status` (`drop_panicked`) and written to the journal (`module.drop_panicked`). ». Remplacer « pour le module bloqué au lancement, `a_failed_launch_ends_the_modules_blocked_before` » par « pour le module bloqué au lancement, `a_failed_launch_says_every_start_it_cancels`, qui joue aussi ce cas ». Remplacer « pour (c), `a_job_refused_at_the_launch_says_start_failed` et » par « pour (c), `a_launch_refusal_says_the_code_of_the_scheduler` (étendu à `module.start_failed`, même cas) et ». Remplacer « Le lâcher de l'hôte lui-même, quand il tombe sans son arrêt, met à l'abri de la même façon les valeurs des modules qu'il tient encore. » par « Le lâcher de l'hôte lui-même, quand il tombe sans son arrêt, met à l'abri de la même façon les valeurs des modules qu'il tient encore, dans l'ordre inverse du tri (point 248) ; sont aussi à l'abri le contexte d'une préparation lâché dans son travail, une issue sans place dans la file et les issues jamais prises, au lâcher de leur file (point 250). ». Lot : `core-L6` | points 241 (a), 241 (c), 242 (d), `docs/manual/modules.md` |
| 251 | (noté, trouvé en refaisant F-3 et F-4 ; **ne change rien** au code de `core-L6`) **Une course reste dans le protocole des bascules du point 124, sur un module qu'on ne voulait déjà plus.** Quand le nœud S3 défait un allumage dont la demande était déjà retirée (un module éteint par une commande, octet « en extinction » ; un module tombé pendant sa préparation, à son issue ou à l'arrêt de l'hôte), une commande d'allumage peut être retenue à tout moment ; elle écrit l'allumage en attente, puis la demande ; l'hôte, lui, a lu la demande avant de prendre l'allumage en attente. Si la commande écrit entre cette lecture et cette prise (à l'issue d'un module tombé, la fenêtre couvre le lâcher de ce qu'il avait préparé), son invocation est dite annulée alors que la demande, revenue, fait repartir le module à la passe suivante, sous l'invocation 0. Cela existait avant ce tour pour l'octet « en extinction » ; le point 241 (d) l'a ouvert aussi au module tombé. Le fermer demande que la demande et les bascules en attente changent ensemble : un seul mot atomique par module (la demande, les deux bascules en attente et l'octet, changés par un échange qui vérifie ce qu'il remplace ; les invocations écrites avant et lues après), ou une commande qui écrit la demande avant la bascule et un hôte qui relit la demande après sa prise. Les deux touchent l'acceptation des commandes (`accept`, `to_switch_on`, `to_switch_off`) et chaque bras de `switch_off`, `switch_on`, de l'issue et de l'arrêt : un amendement à part, avec sa preuve, hors de `core-L6`, à inscrire dans `docs/plan/ETAT.md` et `docs/plan/risques.md`. Ce que verrait le mainteneur d'ici là : très rarement, une commande d'allumage qui reçoit « annulé » alors que le module s'allume quand même. Lot : à planifier (pas `core-L6`) | point 124, point 241 (d) |

Réglages ajoutés au §9 (`EngineCoreSettings`) :

| Réglage | Type | Défaut et origine | Bornes | Unité | Portée ; sources | Prise d'effet |
|---------|------|-------------------|--------|-------|------------------|---------------|
| `engine.project_dir` | chemin | le dossier de travail du processus au lancement (`std::env::current_dir`), `machine = none` ; `reasoning:` un hôte lancé dans son projet le trouve sans option, comme `cargo` | un dossier lisible ; sinon le démarrage est refusé, le chemin dans le message | — | moteur ; session seulement (`--project`, `--set`) : un fichier du projet ne peut pas désigner le projet | au démarrage (`reload(host)`) |
| `engine.service_only.lot_budget_us` | entier | règle dérivée : la période d'un pas de `frame.sim.rate_hz` résolu, en microsecondes, arrondie vers le bas (8 333 µs à 120 pas par seconde), `reads = [frame.sim.rate_hz]`, `machine = none` ; `reasoning:` un hôte sans piste sert ses commandes au rythme d'un hôte qui en a une | 1 à 1 000 000 (au-dessus d'une seconde, une réponse attendrait plus qu'une personne ne patiente ; le premier élément d'une passe part toujours, budget épuisé ou non) | µs | moteur, projet, session | au lot suivant |

Lots (remplacent la ligne L7 du §14) :

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L7a façade, registre d'abord | points 2 à 11 ; `HostLaunch`, `start`, `RunningHost`, `ServedBy` (esquisses ci-dessous) | dans `crates/t3dd_engine` : `src/lib.rs` (il y déclare `pub mod run;` et crée `src/run/mod.rs`, un commentaire de module, à `L7b` dès sa fusion), `src/boot/**`, `src/settings/**`, `src/tasks/**`, `src/service_only/**`, `src/host/**`, `src/stop.rs`, `tests/l7a_*.rs`, ses lignes de `Cargo.toml` et l'option `descriptions` (DEC-234) ; `examples/p1-settings-host/**` (`Cargo.toml`, `src/main.rs`, `README.md`, `tests/mcp_settings.rs`) et son entrée dans `members` du `Cargo.toml` racine ; `docs/manual/settings-host.md` (neuve ; la ligne de `docs/manual/README.md` par l'agent qui conduit) ; **exceptions écrites** : la ligne `DETERMINISTIC_BUILT` de `crates/t3dd_math/src/lib.rs` et la ligne `DESCRIPTIONS_BUILT` de `crates/t3dd_reflect/src/lib.rs` | L5 ; `reglages-L4b`, `commandes-L11`, `ordonnanceur-L5` (fusionnés) ; `commandes-L4d` (`commandes.md` amendement 33) ; les lots de levée `levee-base`, `levee-math`, `levee-alloc`, `levee-journal-collections-profiling`, `levee-reflect`, `levee-settings`, `levee-command`, `levee-mcp-utcp`, `levee-tasks`, `levee-ecs-a`, `levee-frame` ; **pas** `frame-L3`, L6, L8, `commandes-L3`, `levee-scene`, `levee-project` | les tests ci-dessous ; `cargo tree -p p1-settings-host -e normal` ne tient ni `rmcp`, ni `tokio`, ni `hyper`, ni `clap` ; aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main ; `tools/check.sh` |
| L7b façade, le reste | ce que la ligne L7 du §14 garde hors des points 2 à 11 : la création du conducteur, son attache, ses `ServiceHooks` (qui appellent l'application du socle de `L7a` au point de service, et `World::apply_rules` sur les mondes rentrés quand `ecs.*` change), la première image, `initial_frame_period` (`ordonnanceur.md` amendement 26 point 9) ; les modules (`declare` dans l'ordre du tri, leurs ensembles inscrits par là, `prepare`, `install`, arrêt) ; `engine.role`, ses refus, les pistes d'un rôle par commande, l'option `multiplayer-test` de l'exemple ; le fait `memory.copy_saturation_threads` (rangé dans `os.user_cache_dir`) ; les capacités de l'hôte ; `link` selon le profil ; les commandes du socle (`journal.*`, `memory.*`, `error.*`, `name.*`, `engine.*`, `profiling.status`) ; l'exemple `p1-simulation` et ses coquilles (table du §14) ; C-2 ; `check_presence` ; `directory_bytes_reported` ; `engine_role_needs_what_it_needs` ; la fermeture du conducteur dans l'ordre d'arrêt (point 10) | `crates/t3dd_engine/src/run/**` (coquille de `L7a`), `tests/l7b_*.rs`, ses lignes de `Cargo.toml` (DEC-234) ; dans `examples/p1-simulation` : `Cargo.toml`, `src/main.rs`, `README.md`, `src/engine_modules.rs`, `tests/alloc_frame.rs`, `tests/alloc_per_task.rs`, les coquilles des autres lots jusqu'à sa fusion, et l'entrée de l'exemple dans `members` | `L7a` ; L5, L6, L8 ; `ordonnanceur-L5` ; `frame-L3` ; `commandes-L3` ; `levee-ecs-b` (`World::apply_rules`) ; `levee-project` (la marque lit `descriptions`) | C-2, les deux tests ; `engine_role_needs_what_it_needs` ; `project.module.check_presence` ; `directory_bytes_reported` ; aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main |

Tests de `L7a` : dans `crates/t3dd_engine/tests/l7a_*.rs`, `boot_order_holds` (les horloges avant tout fil, les faits lus une fois, le gel avant l'ordonnanceur, l'ordonnanceur avant les valeurs du socle), `every_declared_set_inscribed_once`, `key_declared_twice_names_both_sets`, `command_line_wins_over_files`, `file_value_out_of_bounds_reported_with_its_range`, `socle_settings_take_effect_at_the_next_lot` (mémoire, journal, noms, commandes, ordonnanceur), `reload_host_setting_waits_for_the_next_launch`, `kept_settings_resolve_without_their_reader` (`frame.*`, `ecs.*`), `build_settings_read_and_refused_on_write`, `topology_reread_only_when_its_settings_differ`, `scheduler_has_no_frame_period_without_a_track`, `energy_state_follows_power_facts`, `service_only_loop_sleeps_at_rest`, `service_only_lot_allocates_nothing_when_nothing_changes`, `service_only_lot_budget_follows_its_setting`, `registry_ends_on_facade_thread`, `pending_user_files_written_at_stop` ; dans `examples/p1-settings-host/tests/mcp_settings.rs`, le programme lancé en sous-processus comme le fait un client : `mcp_lists_describes_and_reads_every_setting`, `mcp_write_refused_without_a_grant`, `mcp_written_setting_reads_back_with_its_source` (lancé avec `--grant control`), `project_file_checked_at_start`, `stdout_holds_only_mcp_messages`, `host_stops_when_input_ends`.

Esquisses de signatures (aucun corps) :

```rust
/// What the program of a host gives the facade at launch.
pub struct HostLaunch {
    pub kind: HostKind,
    pub profile: HostProfile,
    pub arguments: Vec<String>,
    /// The sets of the crates the facade does not link (`mcp.*` for the settings host).
    pub sets: &'static [&'static SettingSetDecl],
}

/// Steps 1 to 6 of §3.7: clocks, facts, registry, files, freeze, scheduler, socle values.
pub fn start(launch: HostLaunch) -> Result<RunningHost, EngineError>;

impl RunningHost {
    /// Runs `serve` on a dedicated thread of role `Service` and the service-only loop on the
    /// calling thread, until `serve` returns; then stops in order (point 10).
    pub fn serve_without_track(self, serve: Box<dyn FnOnce(ServedBy) -> std::io::Result<()> + Send>) -> std::process::ExitCode;
}

/// What a server of the host receives.
pub struct ServedBy { /* the frozen registry, an agent source, dedicated threads, resolved sets */ }
impl ServedBy {
    pub fn commands(&self) -> Arc<Registry>;
    pub fn agent_source(&self) -> CallSource;
    pub fn spawn_dedicated(&self, name: &'static str, body: Box<dyn FnOnce() + Send>) -> std::io::Result<()>;
    pub fn resolved(&self, set: &'static SettingSetDecl) -> Box<dyn Reflect>;
}
```

**Bloc du point 155 : les signatures publiques du contrat des modules** (esquisse de signatures, aucun corps ; il remplace le bloc du point 107 et, au §4, le bloc `t3dd_module` pour ce qu'il nomme) :

```rust
// t3dd_module: the contract a module implements and what it is given
pub struct PresentModule {
    pub name: ModuleName, pub extra_domains: &'static [&'static str], pub requires: &'static [&'static str],
    pub hosts: HostSet, pub switch_needs_admin: bool, pub module: &'static dyn ModuleDefinition,
    pub reloadable: bool, pub fingerprint: LoadFingerprint,
    pub needs: &'static [&'static str], pub initial_state: InitialState,
}
pub struct InitialState { pub development: bool, pub shipped: bool }
impl InitialState { pub const fn for_profile(self, profile: HostProfile) -> bool; }   // Headless: development
pub struct BuildMark(pub &'static str);

pub trait ModuleDefinition: Send + Sync {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError>;                           // pure
    fn prepare(&self, context: &mut PrepareContext<'_>) -> Result<Box<dyn PreparedModule>, EngineError>;
}
pub trait PreparedModule: Send {
    fn install(self: Box<Self>, ctx: &mut ServiceContext<'_>, output: &mut StartOutput)
        -> Result<Box<dyn RunningModule>, EngineError>;
}
pub trait RunningModule: Send {
    fn trim(&mut self, scope: TrimScope, report: &mut TrimReport);
    fn settings_changed(&mut self, set: &'static SettingSetDecl, changed: &FieldBits,
                        values: &dyn SettingSetValue, ctx: &mut ServiceContext<'_>) {}
    fn facts_changed(&mut self, changed: &[&'static str], facts: &FactSet, ctx: &mut ServiceContext<'_>) {}
                                                     // changed: the declared names or patterns
    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {}           // when its service was requested
    fn stop(self: Box<Self>, context: &mut StopContext<'_>);       // never waits: asks its threads
}
// every call at the service node is caught: a panic turns this module off, never the engine

pub struct ModuleDeclarations;
impl ModuleDeclarations {
    pub fn new() -> Self;
    pub fn commands(&mut self, set: &'static CommandSet);
    pub fn settings(&mut self, set: &'static SettingSetDecl);
    pub fn components(&mut self, set: &'static ComponentSet);
    pub fn memory_account(&mut self, name: &'static str) -> Result<MemoryAccount, EngineError>;
    pub fn journal_channel(&mut self, name: &'static str, default_level: JournalLevel);
    pub fn family(&mut self, family: SystemFamily);
    pub fn system(&mut self, decl: &'static SystemDecl);
    pub fn fact(&mut self, name: &'static str);          // provided: a fact or a family `prefix.*`
    pub fn reads_fact(&mut self, name: &'static str);    // told by facts_changed
    pub fn stop_wait(&mut self, setting: &'static str);  // one of its settings, in ms: how long its threads may take to end
    pub fn setting_keys(&mut self, keys: &'static str, list: Vec<DeclaredKey>);   // the keys of one of its keyed sets
    pub fn error_codes(&mut self, codes: &'static [&'static ErrorCode]);          // its codes (its `codes::ALL`)
    pub fn offers(&mut self, name: &'static str);                       // a value its preparation offers
    pub fn takes(&mut self, from: &'static str, name: &'static str);    // an offer of a module it requires
    pub fn capability(&mut self, name: &'static str);                   // one of Capabilities::NAMES; given while installed
    pub fn takes_from_host(&mut self, name: &'static str);              // a value the program of the host may give; added by core-L6b
    pub fn resources(&mut self, set: &'static ResourceSet);   // the resources its commands read; readers for the host: command_sets, setting_sets, component_sets, resource_sets, accounts, channels,
    // families, systems, facts, read_facts, stop_wait_setting, keyed_sets (DeclaredKeys), codes,
    // offered, taken, capabilities, same_as
}

pub struct PrepareInputs;                                  // moved once into the preparation's task
impl PrepareInputs { pub fn new(commands: Arc<Registry>, facts: FactSet, clock: MonotonicClock) -> Self;
                     pub fn with_settings(self, copy: Box<dyn SettingSetValue>) -> Self;
                     }
pub struct PrepareContext<'a>;
impl<'a> PrepareContext<'a> {
    pub fn module(&self) -> ModuleName;
    pub fn commands(&self) -> &Registry;
    pub fn facts(&self) -> &FactSet;
    pub fn settings(&self, set: &'static SettingSetDecl) -> Option<&dyn SettingSetValue>;
    pub fn clock(&self) -> MonotonicClock;                 // the engine's clock: keep the copy
    pub fn opener(&self) -> &ModuleOpener;                 // clone it to keep it
    pub fn facts_out(&self) -> &FactOutbox;                // clone it to keep it
    pub fn is_cancelled(&self) -> bool;
    pub fn should_yield(&self) -> bool;
    pub fn publish_progress(&self, ratio: f32, stage: &'static str);
    pub fn scratch(&self) -> &TaskScratch<'a>;
    pub fn blocked(&mut self, capability: &'static str, reason: ErrorMessage,
                   keep: Option<Box<dyn Any + Send>>) -> EngineError;   // return it: the module waits, blocked
    pub fn take_kept(&mut self) -> Option<Box<dyn Any + Send>>;   pub fn shared_commands(&self) -> Arc<Registry>;   pub fn keep_for_host(&mut self, value: Arc<dyn Any + Send + Sync>);   pub fn kept_for_host(&self) -> Option<Arc<dyn Any + Send + Sync>>;   // take_kept: what a blocked preparation kept; the three others added by modules-garde: the frozen registry for a thread of the module (point 189), a value the host holds till its own end, written at once (points 192 et 196)
    pub fn offer(&mut self, name: &'static str, value: Box<dyn Any + Send>) -> Result<(), EngineError>;
    pub fn take_offer(&mut self, from: &'static str, name: &'static str) -> Result<OfferLease, EngineError>;
    pub fn take_host_offer(&mut self, name: &'static str) -> Result<OfferLease, EngineError>;   pub fn emitter(&self, topic: &'static str) -> Result<TopicEmitter, EngineError>;   // take_host_offer: absent gives module.offer_absent, not a failure, added by core-L6b; emitter: one of its own topics, added by modules-garde
    pub fn enlist_priming(&mut self, kind: &'static PrimingKind, payload: TaskPayload)
        -> Result<Priming, TaskError>;                     // added by modules-amorcage
}

pub struct OfferLease;                                     // Send, not Sync, not Clone
impl OfferLease {
    pub fn name(&self) -> &'static str;
    pub fn value_mut(&mut self) -> &mut (dyn Any + Send);  // downcast once, keep the reference
}
// dropping the lease puts the value back in its place, on any thread

#[derive(Clone)] pub struct ModuleOpener;                  // Send, not Sync: no step can hold it directly
// an opening by a revoked opener: TaskError::OwnerRevoked (task.owner_revoked)
impl ModuleOpener {
    pub fn module(&self) -> ModuleName;
    pub fn open_lane(&self, spec: LaneSpec) -> Result<Lane, TaskError>;
    pub fn spawn_dedicated(&self, spec: DedicatedSpec, body: Box<dyn FnOnce(&DedicatedContext) + Send>)
        -> Result<DedicatedThread, TaskError>;
    pub fn spawn_dedicated_indexed(&self, spec: DedicatedSpec, index: u32,
        body: Box<dyn FnOnce(&DedicatedContext) + Send>) -> Result<DedicatedThread, TaskError>;
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError>;   // spec.module set to the module
    pub fn retime_timer(&self, timer: TimerHandle, period: NanoDuration) -> bool;
    pub fn disarm_timer(&self, timer: TimerHandle) -> bool;
    pub fn spawn_fixed(&self, kind: &'static TaskKind, payload: TaskPayload, band: Band) -> Result<(), TaskError>;
    pub fn request_service(&self);                         // running: serve at the next service; blocked: prepare again
    pub fn service_requester(&self) -> ServiceRequester;   // for its commands, through its state in the world
    pub fn earlier_threads_alive(&self) -> u32;            // threads of its earlier lives still running
}
#[derive(Clone)] pub struct ServiceRequester;              // Send + Sync: asks a service, opens nothing
impl ServiceRequester { pub fn request(&self); }   #[derive(Clone)] pub struct TopicEmitter;   impl TopicEmitter { pub fn emit(&self, payload: [u64; EVENT_PAYLOAD_WORDS]) -> bool; }   // Send + Sync; a revoked life: neither does anything
#[derive(Clone)] pub struct FactOutbox;                    // Send, not Sync: no step can hold it directly
impl FactOutbox { pub fn publish(&self, name: &'static str, value: FactValue) -> Result<(), EngineError>; }
// a revoked outbox refuses: module.handle_revoked; DedicatedThread::request_stop is not refused

pub use t3dd_frame::service::ServiceContext;               // { track, world }
pub struct HeldResource { pub name: &'static str, pub remove: fn(&mut World) -> bool }
pub struct StartOutput;
impl StartOutput { pub fn new() -> Self; pub fn resource(&mut self, held: HeldResource);
                   pub fn withhold_capability(&mut self, name: &'static str); }   // for this life
pub struct StopContext<'a>;
impl StopContext<'_> { pub fn track(&self) -> TrackId; pub fn world(&mut self) -> &mut World;
                       pub fn remove_resource(&mut self, name: &str) -> bool; }

pub struct LoadFingerprint { pub toolchain: [u8; 16], pub build_options: [u8; 16], pub api_catalog: [u8; 16] }
pub fn check_load_fingerprint(module: ModuleName, expected: &LoadFingerprint, found: &LoadFingerprint)
    -> Result<(), EngineError>;
pub enum ModuleState { Absent, Off, On, Starting, Stopping, Blocked { capability: &'static str } }

// t3dd_tasks: what ModuleOpener delegates to
#[derive(Clone)] pub struct TaskOpener;                    // holds the shared state by a Weak
#[derive(Clone)] pub struct ThreadWatch;                   // is_finished, stop_requested, request_stop, name (its spec's name, no index)
pub struct TaskOwner { pub module: ModuleName, pub instance: u32 }
pub struct OwnedReport { pub timers_disarmed: u32, pub threads_asked: u32, pub still_running: Vec<ThreadWatch> }   // a watch of every living thread of the life; the caller's vector, reserved
impl TaskOpener { pub fn close_owned(&self, owner: TaskOwner, report: &mut OwnedReport); }   // one life
impl DedicatedContext {
    pub fn index(&self) -> Option<u32>;
    pub fn enlist_priming(&self, kind: &'static PrimingKind, payload: TaskPayload)
        -> Result<Priming, TaskError>;                     // added by modules-amorcage
}

// t3dd_settings: what the facts of a module rest on
impl FactSet { pub fn members(&self, pattern: &'static str) -> FactMembers<'_>; }   // a family, by its sorted range
impl FactSet { pub fn clear(&mut self); }   // empties the set, its room kept; called by take_facts (reglages.md amendment 22 point 14)

// t3dd_module: the host of the modules, what the facade and the tests of the crate employ
pub struct ModuleHostValues { pub history_records: NonZeroUsize, pub install_budget_fraction: f64, pub prepare_warn: NanoDuration, pub max_dedicated_threads: usize }
pub trait CoreSettingsSink: Send { fn sets_changed(&mut self, sets: &[usize], registry: &SettingsRegistry); }
pub struct ModuleHost;
pub struct HostDeclarations<'a>;   // Iterator<Item = (ModuleName, &'a ModuleDeclarations)>, Clone
pub struct LeftOver;   // what a stop or an abandon left, said by module.stop_left_over (t3dd_module::output)
impl ModuleHost { pub fn declare(present: &[&'static PresentModule], directory: &'static [KnownModule], values: ModuleHostValues, clock: MonotonicClock) -> Result<Self, EngineError>; }
impl ModuleHost { pub fn set_core_settings(&mut self, sink: Box<dyn CoreSettingsSink>); }
impl ModuleHost { pub fn values_changed(&mut self, values: ModuleHostValues); }
impl ModuleHost { pub fn types_changed(&mut self, types: Arc<FrozenTypes>); }
impl ModuleHost { pub fn attach_commands(&mut self, commands: Arc<Registry>); }
impl ModuleHost { pub fn board(&self) -> Arc<ModuleBoard>; }
impl ModuleHost { pub fn declarations(&self) -> HostDeclarations<'_>; }   // a named iterator of (ModuleName, &ModuleDeclarations)
impl ModuleHost { pub fn presence(&self, name: &str) -> Option<&ModulePresence>; }
impl ModuleHost { pub fn family_budget_keys(&self) -> Vec<DeclaredKey>; }   // at launch
impl ModuleHost { pub fn initial_state_keys(&self, profile: HostProfile) -> Vec<DeclaredKey>; }   // at launch
impl ModuleHost { pub fn capabilities(&self, into: &mut Vec<&'static str>); }
impl ModuleHost { pub fn prepare_all(&mut self, spawner: &JobSpawner, opener: &TaskOpener, initially_on: &dyn Fn(ModuleName) -> bool, inputs: &mut dyn FnMut(ModuleName) -> PrepareInputs, between_ranks: &mut dyn FnMut(&ModuleBoard)) -> Result<(), EngineError>; }
impl ModuleHost { pub fn launch_recipe(&mut self, target: OwnedStepTarget, set_count: usize) -> Result<GraphRecipe, EngineError>; }
impl ModuleHost { pub fn graphs_in_force(&mut self, generation: u64); }
impl ModuleHost { pub fn graphs_refused(&mut self, generation: u64, code: ErrorCode); }
impl ModuleHost { pub fn serve(&mut self, ctx: &mut ServiceContext<'_>, lent: ServeLent<'_>) -> ServeReport; }   // node S3
impl ModuleHost { pub fn trim(&mut self, scope: TrimScope, report: &mut TrimReport, end: Option<Nanos>) -> bool; }   // node S5
impl ModuleHost { pub fn stop_all(&mut self, ctx: &mut ServiceContext<'_>, cause: ChangeCause) -> LeftOver; }   // the stop of the host
pub struct ServeLent<'a> { pub settings: Option<&'a mut SettingsService>, pub budget: Option<LotBudget> }
pub struct ServeReport { pub installed: u32, pub stopped: u32, pub failed: u32, pub settings_told: u32, pub facts_told: u32, pub served: u32, pub overran: u32, pub recipe_built: bool, pub left_over: LeftOver, pub unfinished: bool }
pub struct ModuleBoard;   // shared with the registry of the commands and the source of the conductor
impl ModuleBoard { pub fn demand(&self) -> ModuleDemand; }
impl ModuleBoard { pub fn pending(&self) -> bool; }
impl ModuleBoard { pub fn raise(&self, bits: ModuleDemand); }
impl ModuleBoard { pub fn take(&self, bits: ModuleDemand) -> bool; }
impl ModuleBoard { pub fn wanted_generation(&self) -> u64; }
impl ModuleBoard { pub fn generation_in_force(&self) -> u64; }
impl ModuleBoard { pub fn take_recipe(&self) -> Option<GraphRecipe>; }   // the facade drops one not above generation_in_force
impl ModuleBoard { pub fn give_recipe_back(&self, recipe: GraphRecipe); }
impl ModuleBoard { pub fn authority_waits(&self, mode: AuthorityCheck); }
impl ModuleBoard { pub fn authority_carried(&self, track: TrackId, lots: u32); }
impl ModuleBoard { pub fn set_wake(&self, wake: WakeHandle); }
impl ModuleBoard { pub fn facts_pending(&self) -> bool; }
impl ModuleBoard { pub fn take_facts(&self, into: &mut FactSet); }
impl ModuleBoard { pub fn place_of(&self, name: &str) -> Option<usize>; }
impl ModuleBoard { pub fn state_of(&self, name: &str) -> Option<ModuleState>; }
impl ModuleBoard { pub fn history(&self) -> &RingReader<ModuleChange>; }
impl ModuleBoard { pub fn request(&self, name: &str, switch: Switch) -> Result<Vec<ModuleName>, EngineError>; }
pub struct ModuleDemand(u8);   // NONE, WORK, FACTS, RECIPE_READY, TRIM_LEFT, COMPILED, TASK_VALUES; is_empty, contains, with
pub struct Switch { pub on: bool, pub cascade: bool, pub dry_run: bool, pub invocation: u64 }
pub enum ChangeCause { HostStart, Command { invocation: u64 }, Failure, HostStop }
pub enum RecordedState { On, Off }
pub struct ModuleChange { pub place: u32, pub state: RecordedState, pub cause: ChangeCause, pub at: Nanos }
pub struct GraphRecipe;
impl GraphRecipe { pub fn generation(&self) -> u64; }
impl GraphRecipe { pub fn authority(&self) -> Option<AuthorityCheck>; }
impl GraphRecipe { pub fn compile(&self, compiler: &GraphCompiler, step: StepTemplate, service: ServiceTemplate, hook: Option<(TrackId, &mut dyn TrackHook)>) -> Result<CompiledTrackGraphs, FrameError>; }   // refuses a service template that is not the main one: module.recipe_not_main
pub mod commands { /* HostStatus, BlockedEntry and the results of module.* */ }
```

Ce qui change par rapport au bloc du point 107 (les signatures de l'hôte des modules, sous `t3dd_module: the host of the modules`, sont ajoutées par le point 220) :
- **ajoutés** :
  - `ModuleDeclarations::offers`, `takes` et `capability` ;
  - l'horloge, argument de `PrepareInputs::new` ;
  - `PrepareContext::clock`, `offer`, `take_offer` et `enlist_priming` (ce dernier à `modules-amorcage`) ;
  - `OfferLease` ;
  - `ModuleOpener::module` et `service_requester`, et `ServiceRequester` ;
  - `StartOutput::withhold_capability` ;
  - `TaskOpener::close_owned` par `TaskOwner` ;
  - `DedicatedContext::enlist_priming` (à `modules-amorcage`) ;
  - `FactSet::members` ;
- **retiré** : le commentaire `enlist_priming` de `ModuleOpener` (plus d'inscription par la poignée) ;
- **nettoyé** : le commentaire mêlé de la ligne `t3dd_tasks` (m2).

Ce que le bloc du point 107 changeait par rapport au bloc du point 67 :
- **ajoutés** : `RunningModule::serve`, `ModuleDeclarations::stop_wait`, `setting_keys` et `error_codes`, `PrepareContext::blocked` et `take_kept`, `ModuleOpener::spawn_dedicated_indexed`, `request_service` et `earlier_threads_alive`, `TaskOwner`, `DedicatedContext::index`, et `request_stop` et `name` sur `ThreadWatch` ;
- **retiré** : `ModuleOpener::enlist_priming`, qui passe à `modules-amorcage` ;
- **changé** : `ModuleOpener` et `FactOutbox` ne sont plus `Sync`, et `TaskOpener` tient l'état partagé par un `Weak` ;
- le sens de `facts_changed` est dit (noms ou motifs déclarés).

Ce que le bloc du point 67 changeait par rapport aux points 37 à 53 :
- **ajoutés** : `ModuleOpener`, `FactOutbox`, `PrepareContext::opener`, `PrepareContext::facts_out`, la vue réduite (`is_cancelled`, `should_yield`, `publish_progress`, `scratch`), `ModuleDeclarations::fact` et `reads_fact`, `RunningModule::facts_changed`, et côté `t3dd_tasks` `ThreadWatch` et `OwnedReport` ;
- **retirés** : `PrepareContext::tasks`, et les quatre ouvertures directes sur `PrepareContext` ; `PrepareInputs` ne porte plus de `TaskOpener` (l'hôte le tient : seconde étape de la reprise) ; `StopContext::remove_systems` (les systèmes sortent des graphes avec la génération).

`CoreSettingsSink` reste une interface de l'hôte, pas du module : il est repris à la seconde étape de la reprise.

**Amendement 26 (2026-11-27, validé par DEC-241)** : ce que la validation de `gpu.md` demande à ce design (sa question 6 ; réponse du mainteneur : `offload` actif par défaut). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (`gpu.md` §13.6, amendement 1 ligne 6) la table « Pris par défaut dans un nouveau projet (hôte « jeu ») » gagne la ligne « répartiteur entre processeur et carte graphique (`offload`) », design `gpu.md`, chantier P2, après celle de la carte graphique : un nouveau projet a ce module actif. Le module `gpu_work_graphs` n'y entre pas : il n'est pas pris par défaut (éteint, DEC-158). Aucun lot de P1 n'en dépend : la ligne est lue par `offload-L1` | §3.2 |

**Amendement 27 (2026-11-28, validé par DEC-233)** : ce que l'écriture de la publication (`frame-L4`) demande aux maths du socle. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (arrêt de l'auteur de `frame-L4` : la publication doit écrire la rotation et l'échelle d'une ligne à partir de son placement global, une matrice 3 × 3, et les maths ne viennent que de `t3dd_math`) **`t3dd_math` tire l'échelle et la rotation d'une matrice 3 × 3.** `Mat3::shear(self) -> f32` : le plus grand produit scalaire, en valeur absolue, entre deux de ses axes normés ; 0 pour des axes orthogonaux ; un axe de longueur nulle compte pour 0. `Mat3::to_scale_rotation(self, shear_tolerance: f64) -> ScaleRotation`, avec `pub struct ScaleRotation { pub scale: Vec3, pub rotation: Quat, pub sheared: bool }` : quand `shear()` ne dépasse pas la tolérance, le résultat est **exact** (l'échelle est la longueur de chaque axe, la rotation celle des axes normés ; `Mat3::from_scale_rotation` redonne la matrice aux arrondis près) ; un miroir (déterminant négatif) est porté par le signe du premier axe de l'échelle ; au-delà de la tolérance, `sheared` est vrai et le couple vient de la **décomposition polaire** `M = R·S` : `rotation` est `R`, la rotation la plus proche de la matrice, `scale` la diagonale de `S`. Jamais de NaN : un axe nul donne une échelle nulle sur cet axe et une rotation complétée par les autres axes, l'identité à défaut. Le calcul n'emploie que les quatre opérations et la racine carrée (les mêmes bits sur toute machine, §3.11) ; la décomposition polaire tourne en un nombre de tours borné par une constante nommée (`Fixed (algorithm)`, avec l'erreur atteinte, prouvée par un test). **Coût** : une matrice sans cisaillement ne paie pas la décomposition polaire (elle est hors du chemin courant) : trois longueurs, trois produits scalaires, une conversion en quaternion, sans appel ni branche qui dépende de la donnée hors du cas cisaillé ; à mesurer par ligne publiée à `bench/frame-pipeline`, à côté de la copie. **Un seul critère** : `GlobalPlacement::is_sheared` (`t3dd_ecs`) lit `Mat3::shear`. Tests : `scale_rotation_of_an_unsheared_matrix_is_exact`, `a_sheared_matrix_gives_its_nearest_rotation`, `a_mirror_is_carried_by_the_first_axis`, `a_zero_axis_gives_no_nan`, `scale_rotation_gives_the_written_bits`. Lot : `frame-L4` (exception : `crates/t3dd_math/src/stored.rs` et son test ; `crates/t3dd_ecs/src/spatial/placement.rs`, le seul corps de `is_sheared`) | §3.11, §4 |
| 2 | (même arrêt) **`WorldPosition::lerp(self, other: WorldPosition, t: f64) -> WorldPosition`** : le mélange de deux positions du monde, en `f64` d'un bout à l'autre (l'interpolation de l'image l'emploie ; écrit ailleurs, ce serait des maths hors de `t3dd_math`). Test : `world_lerp_keeps_far_positions_exact`. Lot : `frame-L4` (exception : `crates/t3dd_math/src/world.rs` et son test) | §4 |
| 3 | (conformité courte de `frame-L4`) **`WorldPosition::distance_squared(self, other: WorldPosition) -> f64`** : le carré de la distance entre deux positions du monde, en `f64` (le lissage de l'image le compare à sa distance de coupe). Test : `world_distance_squared_is_exact_far_from_the_origin`. Lot : `frame-L4` (même exception que le point 2) | §4 |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).
