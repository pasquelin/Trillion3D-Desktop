# core — 12. Plan de tests et de mesures … Résultats de `prep-memoire`
Index : [core.md](../core.md)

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

