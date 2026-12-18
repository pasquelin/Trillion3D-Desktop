# core — 2. Exigences reprises des specs
Index : [core.md](001-core-sommaire-et-validation.md)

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
| `Q-4` indépendance des conteneurs vis-à-vis de l'allocateur global ? | Les conteneurs durables utilisent l'allocateur global ; les données de tâche, une arène. Les tables de `t3dd_collections` acceptent une arène (`allocator-api2`, déjà pris par hashbrown et bumpalo) ; `BitSet` est un conteneur durable (amendement [`011-la-conformite-de-core-l4`](amendements/011-la-conformite-de-core-l4.md)). |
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
