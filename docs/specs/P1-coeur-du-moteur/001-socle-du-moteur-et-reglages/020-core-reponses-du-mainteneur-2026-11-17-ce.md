# core — 13. Écarts, risques, questions ouvertes … Réponses du mainteneur (2026-11-17) : ce qui a changé, et où (partie 2/3)
Index : [core.md](001-core-sommaire-et-validation.md)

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
| Demande du mainteneur (2026-11-17) : le contrôle de conformité au lot d'outillage | LT possède aussi `tools/check.sh conformity` (hors de sa section « Licences », qui reste au lot de la CI de P0) et reçoit les reports inscrits pour ce contrôle dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` (lots `P1-conformity-script-fixes` et `P1-conformity-quoted-names`) | §14 (LT) |
| Relecture du banc `prep-memoire` : la règle de Q-A4 ne pouvait pas se calculer sous macOS (avec « réutilisable », le résident ne rend rien) | Q-A4 se lit sur ce qui quitte l'empreinte en restant résident, et sur la part que macOS en tient pour reprenable (`Reclaimable` de `/usr/bin/footprint`, relevé à ajouter au banc) ; seuils : 90 % reprenable, sans objet sous 10 % ; `memory.status` sous macOS compte l'empreinte | §2 (`Q-6`), §12 (Q-A4) ; demande du banc (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, Q-A4) |
| Rotation `wide` de DEC-123 mesurée (`bench/resultats/P1/prep-maths-rotation.json`, commit `7cc865a`, Rust 1.100.0, au repos selon le banc) | la rotation en série prend `wide` : `f32x4` (1,82 à 2,03 fois la méthode réécrite, 3,73 à 4,11 fois glam) et `f64x2` (1,32 à 1,36 ; 1,78 à 1,87), hors du bruit aux quatre tailles ; la rotation isolée reste la méthode réécrite ; la lecture « dans le bruit, la méthode réécrite reste » tombe, sans objet | §3.11 (en tête, 3.11.2, 3.11.3, 3.11.4), §10, §12, §14 (L2) |
| Demande de l'architecte de `workspace.md` (amendement pour LT, sa question A3) | LT possède aussi `.github/workflows/ci.yml`, `bench/shared/**`, la ligne `members` du `Cargo.toml` racine (raccordée à la fusion, DEC-082) et les tests de listes de variables des bancs ; LT se livre en six passes LT1 à LT6 avec leurs attentes ; `dev.math_usage.measure` défini (éléments publics de `t3dd_math` nommés par crate, et ceux que personne ne nomme) ; deux points signalés : `bench/shared` tenu aussi par les lots de bancs en cours, et la section « Licences » de `tools/check.sh conformity` que LT4 supprime | §3.11.4, §9, §14 (LT et texte qui suit) |
| Plan des lots de P1 (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §3.3, §4), décisions de l'agent qui conduit | L0 inscrit les six crates de P1 absentes de `tools/crates.tsv` (dont `t3dd_settings_macros`) et attend `core.md` et `commandes.md` validés (#1, #3) ; **L0b** nouveau : seul auteur avec L0 de `[workspace.dependencies]` pour P1, clés des cinq autres designs, après les sept validations, sans bloquer L1 (#13) ; L1 nomme `TickIndex` et `TrackId` (#4) ; L5 « réveil armé » (#22) ; L6 attend `ordonnanceur-L4`, `ecs-L6`, `frame-L3`, `commandes-L2`, `reglages-L2` et prend `module_change_waits_for_graphs`, `stopped_module_node_plans_nothing` (#5) ; L7 crée l'ordonnanceur et attache le conducteur (#23), possède `examples/p1-simulation` (manifeste, `main.rs`, `README.md`, entrée `members`, tests C-2 `tests/alloc_frame.rs` et `tests/alloc_per_task.rs`) et crée vides les fichiers des autres lots, table au §14 (#14, #18) ; L8 ne dépend plus de l'outil `t3dd` (#6) ; **L9** nouveau : les quatre bancs (#14) ; réglages de `t3dd_command` déclarés par la façade (#20, acceptée) | §3.7, §9, §12, §14 |
| Alignement de `commandes.md` (#20, son §4, §9.4, §14) | l'ensemble déclaré par la façade pour `t3dd_command` s'appelle `CommandCoreSettings` (domaines `command`, `job`, `event`, `session`, `script`, `gesture`, `confirmation`, `history`, `persist`) ; ses deux points d'entrée : `CommandSettingsValues` passée à `RegistryBuilder::new`, `Registry::apply_settings` appelée depuis `settings_changed` au nœud S3 ; L7 crée vides aussi les trois fichiers de `commandes-L8` dans l'exemple (`tests/commands_end_to_end.rs`, `tests/shipped_outputs.rs`, `scripts/commandes-demo.jsonl`) | §3.7, §9, §14 |
| Demandes de `workspace.md` (amendement LT, amendement [`016-la-conformite-de-core-l8`](amendements/016-la-conformite-de-core-l8.md)) D3 et D5 | `profiling.status` rend `mode` (`off`, `full`, `on_demand`), lu dans `t3dd_profiling::INSTRUMENTATION_MODE` (§9, L7) ; LT possède aussi `tools/conformity/**`, les quatre scripts `tools/gen-carte-crates.sh`, `gen-index-specs.sh`, `gen-squelette.sh`, `normaliser-etudes.sh` (retirés), tout `tools/check.sh conformity` section « Licences » comprise (sous réserve de A2 ; A2 tranchée depuis en (a) par DEC-224 : retirée sans portage), et, dans les bancs qui recopient les listes, les copies, `LEFT_OUT_OF_XTASK` et leur `Cargo.lock` | §9, §14 (L7, LT) |
| Points restants du plan des lots (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §4, n° 25, 31, 35) | L7 attend `commandes-L3` (le manifeste de l'exemple nomme `t3dd_link`) ; L6 dépend de `reglages-L1` et reprend les demandes de `reglages.md` §14 (`settings_changed` au nœud S3, copies publiées, annuaire des modules) ; L7 reprend les siennes (faits, ligne de commande, les deux ensembles de la façade, gel, registre au conducteur, profil de lancement) ; fichiers neufs de l'exemple complétés : `tests/frame_transitions.rs` (`frame-L7`), `tests/settings_integration.rs`, `settings/platforms/*.toml` et le script de démonstration des réglages (`reglages-L6`) | §14 (L6, L7, fichiers de l'exemple) |
| Lecture de conformité (diff `7616056..db22750`, « à reprendre ») | `bench/shared` et « Licences » : règle de `workspace.md` §15.5 et question A2 ; méthodes réécrites gardées seulement si `bench/maths-enveloppe` les mesure plus rapides que glam hors du bruit, sinon glam ; Q-M2 : « identique à la bibliothèque du moteur web compilée en natif sur la machine de référence », la cible WebAssembly à vérifier à l'export ; « cinq familles, quatre méthodes » ; séries sans forme `wide` mesurées à `bench/maths-enveloppe` ; lots de `commandes.md` nommés ; LT4 ajoute `tools/conformity` à `members` ; `prep-maths-rotation.json` cité au §12 ; règle de Q-M1 au §12 alignée sur DEC-122 | §3.11.2, §3.11.3, §12, §13, §14 (L2, LT) ; demande du banc (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, Q-M1, Q-A4) |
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
  une lecture d'horloge 13,4 fois moins chère. **Depuis le amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md) (DEC-228)**, ce gain ne vaut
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
| option « enregistrer seulement quand un profileur est connecté » | **amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`**, lot d'outillage : une feature `instrumentation-on-demand` de `t3dd_profiling`, qui implique `instrumentation` et active l'option `ondemand` du client Tracy ; elle compile sur les trois systèmes (DEC-099). Recommandation : la prendre pour les sessions longues (éditeur, jeu lancé à la main) ; garder l'enregistrement complet pour une capture qui part du démarrage (bancs instrumentés, exemple de P0) |

**Demandes à l'amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`** (lot d'outillage de P1), sous la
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
  navigateur depuis le amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md)), par amendement.
- **Lectures d'horloge prévues par les autres designs** (amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md), DEC-228). Ils nomment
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

