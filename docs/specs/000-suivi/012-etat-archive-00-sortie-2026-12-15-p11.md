# Archive de l'état du projet — sorties de ETAT.md du 2026-12-15 (partie 11/11)
Index : [ETAT-archive.md](001-etat-archive.md)

## Vérifications de la préparation

Relevées le 2026-11-16 sur la machine de référence, après la relecture de conformité.

| Vérification | Résultat |
|--------------|----------|
| `cargo check --workspace --all-targets` | passe (62 crates vides) |
| `cargo fmt --all --check` | passe |
| `cargo clippy --workspace --all-targets`, avertissements refusés | passe |
| `cargo test --workspace` | passe (aucun test : les crates sont vides) |
| `tools/check-conformite.sh` | 0 erreur ; sept contrôles, dont les noms de l'app de référence et le code propre ; douze cas de violation essayés sur une copie après durcissement |
| Générateurs | `tools/gen-index-specs.sh` et `tools/gen-carte-crates.sh` relancés : 27 specs, 417 défauts relevés, 62 crates |
| Contrôle des licences (`cargo deny`) | **non exécuté en local** : l'outil n'est pas installé sur la machine. La CI l'a exécuté. Aucune dépendance externe n'est encore utilisée par une crate ; la stack a été résolue à part (table ci-dessus). |
| CI | **exécutée une fois, avec succès**, sur le premier commit (`6f639ff`). Elle repassera sur le commit des revues de préparation, une fois demandé et poussé par le mainteneur. |
| Git | premier commit fait et poussé ; dépôt privé `Trillion3D-Desktop` sur GitHub (DEC-043, DEC-044) |


### Sorti de « En attente du mainteneur » le 2026-12-15 (texte intact)

- **Code de P1, le 2026-11-20 au soir** : `core-L2` (`ac28f96`, `t3dd_math`) et `core-L3`
  (`2273346`, `t3dd_alloc`) sont fusionnés et poussés. Chacun a passé trois tours de
  relecture complète, la conformité et `tools/check.sh`. Amendements faits sans question
  (DEC-233) : `core.md` 6 à 10 et `workspace.md` 6 et 7. Puis `core-LT2` (`7d6bcb3`, bancs
  en Rust : `bench-runner`, mesure du temps de build en séries, un seul jeu de statuts de
  sortie) est fusionné et poussé, après trois tours, la conformité et `tools/check.sh`. Puis
  `core-L4` (`71aa1f7`, `t3dd_collections`), de même, avec `core.md` amendements 11 et 12 et
  `workspace.md` amendement 8. Puis `core-LT2b` (outillage : compilateur C d'Android en CI,
  `bench-runner` portable, pression thermique lue sous Linux et Android), de même, avec
  `workspace.md` amendements 9 à 12. Puis `core-L5` (`0ae89fa`, `t3dd_journal`), de même, avec
  `core.md` amendements 13 et 16 et `frame.md` amendement 1 ; la façade (L7) devra appliquer
  les réglages du journal avant de créer les fils du moteur. Puis `ordonnanceur-L0` (`4051b3f`,
  manifestes de `t3dd_topology` et `t3dd_tasks`), propre dès le premier tour, conformité et
  `tools/check.sh` passés. Règle née de ce lot : DEC-234 (un lot n'écrit dans un manifeste
  que les dépendances que son code emploie ; `ordonnanceur.md` amendement 2, `frame.md`
  amendement 2). Puis `frame-L0` (`003c4be`, `t3dd_frame` déclaré : options et modules), un
  tour, conformité et `tools/check.sh` passés ; `frame.md` amendement 3 donne l'armement du
  réveil au repos à frame-L5. Puis `core-L8` (`414d981`, `t3dd_project` : création d'un projet,
  liste des modules, marque de build, git), après trois tours, la conformité (amendement 17)
  et `tools/check.sh` ; amendements `core.md` 14 (points 1 à 23) et 17. Les corrections du
  tour 3 et de la conformité n'ont pas eu de tour de plus.
  Puis `ecs-L1` (`f92a8ea`, `t3dd_reflect` : la réflexion), après trois tours, la conformité
  (amendement 5) et `tools/check.sh` ; amendements `ecs.md` 2 à 5, `core.md` 15. En cours :
  - état au 2026-11-23, en relecture complète (amendements `ecs.md` 9 à 12, `commandes.md` 5
    et 6, `reglages.md` 4 et 5, `ordonnanceur.md` 5, `core.md` 20) :
    - `ecs-L2` (dérivation `#[derive(Reflect)]`) : **fusionné** après trois tours et la
      conformité (amendements `ecs.md` 9, 13, 14 ; `core.md` 20) ; la seconde passe `ecs-L2b`
      (attributs `untrusted`, `trusted`, `path`, mots des drapeaux du catalogue) part dès la
      fusion de `commandes-L1` ;
    - `ecs-L3` (le monde) : **fusionné** après trois tours et la conformité (amendements
      `ecs.md` 11, 12, 15, 16) ; à `ecs-L6` : prendre le compteur d'emprunt des dispositions une
      fois par nœud (T-ECS-1), non une fois par tâche (amendement 15) ;
    - `web-target` (crates centrales pour le navigateur ; `core.md` amendement 21) : **fusionné**
      après deux tours et la conformité (trois mineurs corrigés) ; à trancher en P8b : avant
      toute source donnée par l'hôte, la date (1970) est marquée `given` comme une vraie date ;
      `tools/check.sh web-target` demande la cible web sur le compilateur épinglé ;
    - `scene-L1` (format et migration) : **fusionné** (`9533ad84`) après trois tours et trois
      passages de conformité (`scene.md` amendements 5 à 9) ; la dernière correction (quelques
      lignes, `rename`) relue par l'agent qui conduit ; `ecs-L2b` écrira les infinis et le lecteur
      de valeurs réutilisable (`ecs.md` amendement 17) ; le test qui relit `inf` dans un composant
      va au premier lot de la scène fusionné après `ecs-L2b` ;
    - `scene-L0` (squelette de `t3dd_scene`) : **fusionné** après un tour propre et la
      conformité (`scene.md` amendements 3 et 4) ; clippy passe avec et sans `engine` (lancé à
      la main) ; `scene-L1` (format et migration) en écriture ; à faire par le prochain lot d'outillage
      (`core-LT`) : une étape de `tools/check.sh` qui construit `t3dd_scene` sans `engine` ;
      `scene-L1` et `scene-L8` ferment derrière `engine` leurs sous-modules qui ont besoin du
      moteur ;
    - `reglages-L1` (`t3dd_settings`) : **fusionné** après trois tours et deux passages de
      conformité (amendements `reglages.md` 3 à 10, `core.md` 22) ; `SettingsRegistry::schema`
      reste à écrire ; `reglages-L2` (macros) : **fusionné** (`cab93966`) après trois
      tours et la conformité (`reglages.md` amendements 11 et 12) ; les tests des refus, ajoutés
      après la conformité, relus par l'agent qui conduit ; `reglages-L3`, `L4`, `commandes-L2` et
      `core-LT3` attendent `commandes-L1` ; `scene-L2` (document,
      identités, index) en écriture ;
    - `frame-L1` (temps et pistes) : **fusionné** après trois tours et la conformité (`frame.md`
      amendements 4 à 6) ; à `frame-L6` : déclarer les réglages et cibles de l'horloge, et le test
      d'une valeur relevée qui attend le rechargement de l'anneau ;
    - `commandes-L1` : **fusionné** (`c521b4bf`) après trois tours et neuf passages de
      conformité ; les points de reprise appartiennent à un processus (`commandes.md` amendements
      14 à 19 : prise unique, récolte qui lit avant de verrouiller et retient, rejeu qui repose
      toutes les lectures, points sans fiche ni copie) ; la dernière correction relue par l'agent
      qui conduit ; à vérifier sous Windows : renommer un fichier tenu garde-t-il son verrou ;
    - `ecs-L2b` (attributs `untrusted`, `trusted`, `path`, infinis gardés depuis une scène, lecteur
      réutilisable sans allocation, `#[reflect(crate = "…")]`) : **fusionné** (`2ca57588`) après
      deux tours et la conformité (`ecs.md` amendement 18) ; la dernière correction (`super` après
      un `self` en tête du chemin) relue par l'agent qui conduit ;
    - `commandes-L2` (macros `#[command_set]`, `#[command_args]`, `#[command_result]`,
      `#[event_topic]` ; les 44 commandes du socle déclarées par la macro, identiques au
      caractère près ; grammaire en `const fn` ; `phase` d'un geste vérifiée ; bornes de la
      réflexion nommées par une constante) : **fusionné** (`aaa2c421`) après trois tours, la
      conformité et la relecture de ses corrections (`commandes.md` amendements 20 à 23,
      `ecs.md` amendement 19) ; `reglages-L4` peut partir ;
    - `reglages-L3` (fichiers de réglages : fichier du joueur, fichiers d'auteur, fusion à trois
      voies, migration, stockage ; `t3dd_command`, `toml_edit`, `zmij` au manifeste, DEC-234) :
      **fusionné** (`a0daeef2`) après trois tours (les corrections du troisième non relues par un
      quatrième), la conformité et ses 12 corrections (`7e6c2c0a`) ; `reglages.md` amendements 13
      à 15 ; `reglages-L4` part ;
    - `commandes-L5` (`t3dd_utcp` : le manuel UTCP, gabarits `http`, `sse` et `cli` par système
      du client, schémas des outils) : **fusionné** (`c0711fae`) après trois tours (les
      corrections du troisième non relues par un quatrième), la conformité et ses corrections
      (`796c1cd0`) ; `commandes.md` amendement 24 points 1 à 16 ; le gabarit Windows est conçu
      sans avoir tourné : l'essai sous Windows sera son premier passage ; à suivre : l'étape
      `command-parity` couvre `t3dd_utcp/manual`, `core-L7` lit les mêmes variables de dossiers
      (`UNIX_/WINDOWS_FOLDER_VARIABLES`), `commandes-L6` tient la sortie ASCII sur la sortie
      standard seule et déclare `utcp.cli.program` et `utcp.cli.inherited_variables` ;
    - `reglages-L4a` (le service des réglages prêté, sa passe par lot de service, le catalogue
      figé, les commandes `setting.*`, le schéma, le manuel `settings.md`) : **fusionné**
      (`c8b9765d`) après trois tours, deux lectures de conformité et une dernière correction
      relue par l'agent qui conduit ; `reglages.md` amendement 16 points 1 à 25 ; un bloquant
      trouvé par la conformité (un contexte retiré dans la passe coupait les changements d'un
      autre) corrigé et prouvé par trois tests ; `reglages-L4b` attend `commandes-L11` ; à
      suivre : le test des fichiers livrés reçoit l'annuaire des modules de son projet avant L6 ;
    - `ordonnanceur-L3` (graphes : compilation, liaison, installation, lancement, nœuds
      exclusifs, jalons et signaux, ports de fin ; une famille de traits d'atomiques ; modèles
      loom sur le code du moteur) : **fusionné** (`719cc167`) après trois tours, trois
      relectures ciblées de la course signal / libération / installation, la conformité et ses
      corrections (`2b0c58f2`, non relues par un tour de plus) ; `ordonnanceur.md` amendements 12
      à 20 ; corrige aussi `l2_probe` sous forte charge ; à surveiller :
      `l2_threads::a_keeper_costs_no_wake_for_a_task` a compté 2 réveils au lieu de 1 une fois,
      sous une charge de 30 à 47, puis 14 passages verts ;
      `l3_no_allocation::every_queue_full_during_a_run_allocates_nothing` a vu 158 octets une
      fois, sous charge, puis 15 passages verts ;
      `t3dd_journal::the_file_of_the_journal_receives_each_record` a échoué une fois, trois
      contrôles complets tournant ensemble, puis 3 passages verts ; `ordonnanceur-L4` part ;
    - `commandes-L11` (état publié et catalogue figé, lectures et essais à blanc à S2,
      commandes préparées, relevé global des appels, réveil du conducteur, échéance de S2) :
      **fusionné** (`f5087db3`) après trois tours, cinq lectures de conformité et une dernière
      correction relue par l'agent qui conduit ; `commandes.md` amendement 25 points 13 à 21 ;
      `reglages-L4b` part ; à suivre : l'export d'un script fusionnera l'anneau global avec
      celui de la piste principale (point 19) ;
    - `ordonnanceur-L4` (voies ordonnées, minuteurs groupés, travaux de commande en pas, gardien
      du temps, travaux de fond qui cèdent à la chaleur) : **fusionné** (`a06b737e`) après trois
      tours (le dernier sans tour de plus), quatre lectures de conformité et une dernière
      correction de commentaires relue par l'agent qui conduit ; `ordonnanceur.md` amendements
      21 à 24 (points 1 à 14) ; deux défauts graves trouvés et prouvés par des modèles loom (une
      file ordonnée bloquée ; une voie arrêtée jamais reprise au repos, par la course d'une
      visite du masque) ; un écart assumé : un modèle lit `waiting` par `fetch_add(0)`, loom ne
      modélisant pas l'ordre total SeqCst (limite écrite de loom 0.7.3) ; `core-L6` attend
      encore `ecs-L6` et `frame-L3` ;
    - `core-LT3` (commandes `dev.*` d'`xtask` par la macro, `cargo xtask catalog|call|help` avec
      `--arg`, `dev.check.run` et son shell déclaré, `dev.target.check` par cible,
      `dev.math_api.check` et `dev.math_usage.measure` sur les listes du mainteneur, mesure du
      temps de build) : **fusionné** (`a62fc81a`) après trois tours, la conformité, ses
      corrections relues par un tour de plus, puis six dernières corrections relues par l'agent
      qui conduit ; `workspace.md` amendement 14 points 1 à 12 ; Windows (Git Bash, lanceur de WSL)
      conçu sans avoir tourné : la CI de la porte sera son premier passage ; deux tests ignorés de
      `dev.target.check` à voir à la CI ;
    - `ordonnanceur-L4` : arrêté avant le code (branchement sur L2 et L3, `JobRunner` vers
      `Registry::step_job` sans cycle, réglages, codes, état d'énergie) ; amendement 21 en écriture ;
      `scene-L3` (compositions : instances, surcharges, inclusions, résolution avec réserve
      des valeurs décodées, détachement « tout ou refus ») : **fusionné** (`71c7b5c4`) après
      trois tours, quatre lectures de conformité et une dernière correction relue par l'agent
      qui conduit ; `scene.md` amendements 15 et 16 (points 1 à 18), `ecs.md` amendement 19
      point 3 (`FrozenTypes::stamp`) ; limite écrite (point 18) : une surcharge de champ se
      réécrit par tout son composant ; DEC-235 : les lots
      de bancs passent après tous les lots du moteur, seuls `ecs-L9` et `frame-L8` avant la porte ;
    - `ordonnanceur-L2` (noyau d'exécution) : **fusionné** (`c11bfd30`) après trois tours et huit
      passages de conformité ; protocole de recherche et de sommeil écrit une fois
      (`ordonnanceur.md` amendements 9 à 11), modèle loom fidèle, un scénario ciblé par mécanisme ;
      la dernière correction (une barrière à l'armement d'une échéance) relue par l'agent qui
      conduit ; `ordonnanceur-L3` (graphe) en écriture, `ordonnanceur-L4` attend `commandes-L1` ;
    - `scene-L2` (document, identités, clés d'ordre, index, retrait et remise sans perte, index
      inverse des références) : **fusionné** (`0553921f`) après trois tours, une conformité, trois
      tours sur ses corrections et une conformité finale (`scene.md` amendements 10 à 13, le 13 en
      24 points ; `ecs.md` amendement 19 point 2) ; `scene-L3` (compositions) en écriture ;
  - `core-L8-fix` : **fusionné** (`614e9d39`) après trois tours et la conformité. Le test
    `a_creation_of_the_same_game_running_is_refused` est rendu déterministe (sous macOS, un
    programme lancé au même instant héritait un moment du fichier verrou fermé sans être
    effacé) ; une faille rare du moteur corrigée (`core.md` amendement 23) : une création
    vérifie que le chemin désigne toujours son fichier verrou et recommence sinon ; un volume
    qui ne verrouille pas envoie la copie à l'écart ; Windows (partage, accès refusé) relu sur
    la doc de std, **pas compilé sur la machine** : la CI Windows de la fin du chantier sera son
    premier passage ;
  - tests de `t3dd_tasks` (`tests/l2_probe.rs`) trop lents sous forte charge : un défaut du
    moteur (le démarrage attendait des workers de service sans cœur), corrigé dans
    `ordonnanceur-L3` (amendement 17), pas encore fusionné ;
  Puis `ordonnanceur-L1` (`dc047a1`, `t3dd_topology` : lecture du processeur), après trois tours,
  la conformité (amendement 4, `core.md` 18) et `tools/check.sh` ; le code Linux, Android et
  Windows n'est pas compilé sur la machine de mesure. Le 2026-11-23, la limite hebdomadaire
  d'`opus` a coupé les agents ; l'agent qui conduit a fini une correction de quatre lignes et le
  règlement d'un conflit, relus ensuite par un agent `opus`. Au lot LT suivant : `bench-runner`
  et `bench/prep-ordonnanceur` prennent `t3dd_base::noise` (règle du bruit, quartiles, `real`).
  Reports écrits : test du code machine des maths à `core-L9` (amendement 7) ; gain du min et
  du max sans NaN sur x86 à la remesure de L9.
  Report de `core-LT2` (`workspace.md` amendement 7, point 4) : la partie « machine » de
  `bench-runner` (verrou dans `/tmp`, date par le programme `date`, pression thermique lue sous
  macOS seulement) : faite par `core-LT2b`, sauf la liste des processus et la charge hors
  macOS (`ps`), reportées à une passe LT suivante par `sysinfo` (`workspace.md` amendement 10).

- **Code de P1, le 2026-11-20** : quatre lots fusionnés et poussés. `core-L0` (`efc21dd`) et
  `core-L0b` (`be3cfe8`) sont les clés des dépendances. `core-LT1` (`c9e3821`) est l'outillage :
  graphe des crates, features de plateforme, `target-check`, profileur à la demande.
  `core-L1` (`7645c7b`) est `t3dd_base`. Chacun a passé trois tours de relecture complète, la
  conformité et `tools/check.sh` ; le test d'horloge entre fils passe aussi en release.
  Amendements validés : `core.md` 4 et 5 (DEC-229, DEC-230), `workspace.md` 3 à 5 (DEC-229,
  DEC-231, DEC-232). En cours :
  - `core-L2` (`t3dd_math`, rebasé pour compiler) ;
  - `core-L3` (`t3dd_alloc`) ;
  - `core-LT2` (bancs en Rust).
  Les étapes `web-target` et `mobile-targets` ne contrôlent rien tant qu'aucune crate ne porte
  `kind = "socle"` ni `web-target = true`. Une étape de tests en release est demandée au lot LT
  suivant.

- **Code de P1, le 2026-11-19 au soir** : la série de nuit tourne (lancée par l'agent à
  20 h 14, arbre `mesures-p1`) ; aucun cargo pendant ce temps. Cinq lots sont écrits sans
  compilation, chacun sur sa branche : `core-L0` (relu, conformité : fusionnable),
  `core-L0b` (relu, conformité : fusionnable ; puis `libm`, `kira` et `joltc-sys` retirés),
  `core-L1` (`t3dd_base`, avec les erreurs de l'amendement 2), `core-L2` (`t3dd_math`, sur
  `libm`), `core-LT1` (contrôle du graphe des crates). Après la série : résolution et
  `cargo deny` dans un projet d'essai, `tools/check.sh`, relecture complète des trois derniers,
  puis fusions dans l'ordre L0, L0b, L1, LT1, L2. Amendements nés des lots : DEC-226, DEC-227.

- **Porte STOP-design de P1 : franchie le 2026-11-19** (DEC-225, les huit designs validés).
  Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure ; une mesure
  qui donne tort au défaut se reporte par amendement. Deux budgets des commandes sont manqués
  aujourd'hui (5 µs pour le réveil, 100 µs pour la latence ; mesures chargées : 11,8 µs et 123 à
  311 µs) : s'ils le restent au calme, ils reviennent au mainteneur avec la mesure.

- **Ce qui attend la mesure de cette nuit** (2026-11-19 ; seuls `prep-commandes-reveil` et
  `prep-ordonnanceur` sont mesurés, commandes 5 à 7 puis la 8 au matin) : la question 7 de
  l'ordonnanceur (la lecture de « quatre pas dans le bruit » contre la règle commune,
  `ordonnanceur.md`), le budget de 5 µs du côté du réveilleur (`prep-commandes-reveil`, fiche
  de `commandes.md`) et la forme de la socket de l'hôte (`prep-commandes-socket`, dont la
  forme A attend sa correction).

- **Mode basse consommation** : pendant la partie E de `prep-ordonnanceur`, il le bascule
  lui-même quand l'agent le lui demande.

- Tout est relu : les amendements de la passe de cohérence du 2026-11-19 (`fbc4886`,
  `2fac2a7`, `7875b83`, `11d31d1`, puis `67ce740`, `40f6081`, `1dfc499` après deux
  contre-relectures) ont reçu une dernière lecture « prêt ». La lecture de conformité courte qui suivait le report des réponses du
  mainteneur a été faite (`154fa75`) : les retouches plus anciennes sont relues.

- Choix faits par l'agent qui conduit pendant l'accord des designs, à relire à la porte :
  une seule copie de secours, au socle (`commandes.md` §3.4.1), que les réglages et la
  scène emploient ; `scene.changes.clear` est la seule commande `destroy` de P1, sous
  confirmation, et `history.clear` se récupère ; aucune commande de P1 ne déplace ni ne
  renomme les fichiers d'un document (renvoyé à P4 avec la suppression) ; un seul lecteur
  de valeurs par la réflexion ; `xtask/**` et `tools/check.sh` à un seul lot d'outillage ;
  les noms repris d'une autre bibliothèque ou trop proches de l'app de référence remplacés par les
  nôtres (table au §13 d'`ecs.md`) ; le graphe de service d'une piste installé par le
  conducteur entre deux lots ; les essais compilés des architectes cités comme essais,
  jamais comme mesures. Choix d'architectes consignés au §13 de leur design : angles en
  degrés et unité déclarée par champ pour les arguments de commande ; toute écriture de
  fichier garde la version précédente.

### Sorti de « Choix faits en l'absence du mainteneur » le 2026-12-15 (texte intact)

| 2026-11-17 | Un `cargo build` sans option à la racine ne construit que les crates du moteur (`default-members = ["crates/*"]`) : ni `xtask`, ni l'exemple. Les commandes avec `--workspace` et `cargo run -p …` couvrent tout. | Critère C-1 (`05-criteres-chiffres.md`) : il chronomètre `cargo build` ; l'outil de mesure ne doit pas se chronométrer lui-même. Pratique courante des workspaces Cargo. |

| 2026-11-17 | L'outil `xtask` reste sans dépendance (JSON lu et écrit à la main). | Brief P0, tâche 3 ; ses dépendances entreraient dans le `Cargo.lock` du workspace et dans tout build `--workspace`. |

| 2026-11-17 | Le lot 4 (CI) démarre pendant la relecture du lot 2 et se fusionne à son rang, après le lot 3. Ses étapes qui utilisent `xtask` sont écrites d'après l'interface du lot 2 et vérifiées à la fusion. | DEC-082 ; `bench/README.md` : une mesure se fait seule sur la machine, donc tout ce qui compile passe avant le lot 3. |

| 2026-11-17 | `cargo-deny` 0.21.0 installé sur la machine de référence. | Brief P0, tâche 9. |

| 2026-11-17 | Deux mesures lancées en même temps dans le même dossier de build sont refusées par un verrou ; le verrou « un seul banc sur la machine » reste une consigne, à faire tenir par l'outillage des bancs. | `bench/README.md` (« un seul banc à la fois ») ; noté pour le lot 3. |

| 2026-11-17 | Un seul script, `tools/check.sh`, déroule tous les contrôles d'un lot, avertissements refusés ; la CI appelle le même script. Les contrôles d'`AGENTS.md` y renverront à la fusion du lot 4. | DEC-089 : la CI ne tourne qu'à la porte, donc ce qu'elle refuse doit être refusé avant la fusion d'un lot. Pratique courante : une seule source pour les contrôles locaux et ceux de la CI. |

| 2026-11-17 | La CI installe `cargo-deny` par `cargo install` à version épinglée, sans action tierce de plus. Elle contrôle aussi les avis de sécurité et les versions retirées, dans un job à part : un avis publié entre deux portes peut la faire échouer sans aucun commit. | Brief P0, tâche 9 ; DEC-061. Pratique courante des dépôts Rust pour les avis de sécurité. |

| 2026-11-17 | La CI refuse les avertissements par le réglage `build.warnings` de Cargo, et non plus par `RUSTFLAGS`, qui remplaçait les options de `.cargo/config.toml` (le niveau de CPU `apple-m1` n'était pas appliqué). Elle compile aussi le build instrumenté (`--all-features`) et la documentation. | Brief P0, tâche 9 ; notes de version de Cargo 1.97. |

| 2026-11-17 | Le lot 4 possède, en plus de `ci.yml` et `deny.toml`, `tools/check.sh` et la section « Licences » de `tools/check-conformite.sh`. | Mêmes raisons ; le brief ne donnait que les deux premiers fichiers. |

| 2026-11-17 | Le lot 4 (CI) se fusionne juste après le lot 2, avant les mesures du lot 3, et non à son rang. | `bench/README.md` : une mesure se fait seule sur la machine, donc tout ce qui compile passe avant. Les fichiers des lots 3 et 4 ne se croisent pas, et le lot 3 reçoit ainsi le script de contrôles unique. |

| 2026-11-17 | L'outil de mesure du temps de build tourne de bout en bout par une étape de `tools/check.sh` lancée seulement quand on la nomme (`build-time-tool`), que la CI appelle ; ses résultats s'appellent `<mesure>.not-a-measure.json` et la CI les garde 7 jours. | Relecture de conformité du lot 4 : ce que la CI refuse doit pouvoir être refusé avant la fusion d'un lot (DEC-089) ; `08-machine-de-reference.md` : rien de ce que la CI chronomètre n'est une mesure. |

| 2026-11-17 | La règle « une feature Cargo compile sur les trois systèmes » n'est pas écrite : c'est une règle nouvelle, laissée au mainteneur. La CI et `tools/check.sh` construisent avec `--all-features` parce que la seule feature d'aujourd'hui, `instrumentation`, le permet ; le script dit quoi changer le jour où une feature sera liée à une plateforme. | `04-stack-imposee.md` isole les SDK propriétaires « derrière une option de compilation », sans dire laquelle. |

| 2026-11-17 | `cargo xtask crate-graph` refuse tout paquet pris par un chemin hors du workspace : une dépendance déclarée par un membre, mais aussi un `[patch]` ou un `[replace]`, lus dans `Cargo.lock`. | DEC-061 et DEC-077. Vérifié sur un workspace d'essai avec `cargo-deny` 0.21.0 : son contrôle des sources ne regarde pas une dépendance par chemin, et son contrôle des licences saute une crate `publish = false` où qu'elle vive. |

| 2026-11-17 | Un résultat de mesure enregistre en plus l'empreinte de chaque fichier modifié, l'état thermique avant et après, l'éditeur de liens et le compilateur C. Le dossier personnel n'y paraît jamais (`<home>`). | `05-criteres-chiffres.md`, « Conditions », et « ne jamais publier un chiffre non reproductible » ; relecture de conformité du lot 2. |

| 2026-11-17 | Le lot 3 possède, en plus des fichiers du brief, la fiche du banc `bench/temps-de-build/README.md` et la commande du banc `bench/temps-de-build/measure.sh`, et traduit en anglais les commentaires français des trois fichiers de configuration. | `bench/README.md` : un banc a sa fiche ; `07-conventions-rust.md` : commentaires en anglais. |

| 2026-11-17 | Pour chiffrer ce que la version expérimentale ferait gagner (tâche 6), le lot 3 installe une nightly datée par rustup, hors de `rust-toolchain.toml`. | Brief P0, tâche 6 ; DEC-045 : le canal reste stable, le mainteneur décide sur les chiffres. |

| 2026-11-17 | La liaison dynamique des crates du moteur n'est mesurée que dans ce que le squelette permet : aucune crate du moteur n'a encore de code à lier. Le lot 3 décrit le mécanisme et la commande à relancer en P1. | Brief P0, tâche 4 : « chaque choix porte son chiffre » ; un chiffre sur des crates vides ne dirait rien. Pratique des autres moteurs : liaison statique par défaut, liaison dynamique en option de développement. |

| 2026-11-17 | Deux charges de mesure : « moteur » (`cargo build` simple, ce que C-1 chronomètre, sans édition de liens) et « exemple » (l'exemple instrumenté, seul exécutable du dépôt qui lie du code). En incrémental, la crate modifiée de la charge « exemple » est l'exemple lui-même. | `05-criteres-chiffres.md`, C-1 ; un éditeur de liens ou un backend ne se compare que là où quelque chose se lie. |

| 2026-11-17 | Les crates `cc`, `shlex` et `find-msvc-tools`, qui ne servent qu'aux scripts de build, passent à `opt-level = 0` en dev. C'est le seul changement de valeur du lot 3. | Mesure : −29 % sur le build à froid de l'exemple (`bench/resultats/P0/variantes/exemple-cold-cc-o0.json` contre `exemple-cold-temoin-2.json`). |

| 2026-11-17 | Éditeur de liens d'Apple par défaut ; pas de Cranelift ; aucune liaison dynamique activée ; `debug = "line-tables-only"` gardé. | Mesures du lot 3 (`bench/temps-de-build/README.md`) : `lld` ne lit pas le SDK de macOS 27 ; Cranelift demande la nightly (DEC-045), refuse le plancher `apple-m1` et ne gagne rien en incrémental ; les autres écarts sont dans le bruit. Pratique des autres moteurs en Rust sous macOS : éditeur de liens du système. |

| 2026-11-17 | Le mécanisme de sélection du niveau de CPU au lancement n'est pas livré en P0 : seul le plancher `apple-m1` est activé, et la recette d'un build au niveau de la machine est écrite. Recommandation du lot 3, à trancher en P7 : sur Apple, un seul exécutable au plancher et des noyaux choisis à l'exécution ; sur x86-64, un exécutable par niveau et un lanceur. | Brief P0, tâche 5 : « décrire le mécanisme de sélection ». Vérifié sur la machine : la détection à l'exécution répond juste sous macOS. C'est un écart à T-BUILD-2, déclaré dans le design. |

| 2026-11-17 | **Remplacé par DEC-118 (1.100.0).** La toolchain est épinglée à 1.99.1, la version de la machine de référence, et non à la stable du jour (1.100.0, sortie le 2026-11-12). | Brief P0, tâche 6. Cargo 1.100 change la disposition de son dossier de build, et les tests de l'outil de mesure n'ont tourné qu'avec 1.99 ; l'épinglage avance quand ils passent avec la nouvelle disposition, et les chiffres se refont alors. |

| 2026-11-17 | Pas de cache de build partagé entre arbres de travail pour l'instant. | Mesure du lot 3 : le premier build d'un arbre neuf coûte moins d'une seconde pour le moteur, quatre pour l'exemple. La question se repose en P1 et se tranche avant P2, à l'arrivée des grosses dépendances. |

| 2026-11-17 | Le verrou « un seul banc à la fois sur la machine » est tenu par la commande du banc (`bench/temps-de-build/measure.sh`), qui refuse aussi de partir quand un compilateur ou une mesure tourne, attend une machine calme et relève les conditions. Ses seuils sont des réglages : charge totale 400 %, attente 600 s. L'outil `cargo xtask build-time`, lancé directement, ne tient que le verrou de son dossier de build. | `bench/README.md` : un seul banc à la fois ; relecture complète du lot 3. La limite de 400 % est un raisonnement (quatre cœurs sur douze), pas une mesure. |

| 2026-11-17 | Les séries publiées ont été reprises après la correction du script du banc au second tour de relecture, qui changeait la règle d'attente : elles sortent de sa version `2f6a5f7`, lancée sur le commit `25c918e`. Elles n'ont **pas** été reprises après les trois retouches suivantes du script : le nettoyage du troisième tour (`e5d4741`), le verrou pour toute la machine, le refus quand l'outil de mesure tourne et la lecture des réglages (`46754db`), puis l'en-tête seul (`b9888dc`). Les variantes, qui portent les choix du lot, sortent elles des premières versions du protocole (sans attente, puis attente sur le seul processus le plus occupé) et n'ont pas été reprises non plus. | `docs/regles/agents/mesures.md` : « un chiffre sorti d'un banc corrigé depuis ne se publie pas ». Deux comparaisons avec un faux `cargo`, pour une série lancée seule avec les réglages par défaut : le relecteur du troisième tour entre la version `2f6a5f7` et le nettoyage ; l'implémenteur entre la version `2f6a5f7` et la version finale, sur les trois mesures (statut, sorties, relevé, journal, commande reçue par `cargo`) : aucune différence. Aucune des 75 séries n'en chevauche une autre. Limites : la boucle d'attente n'a pas été comparée sous une charge au-dessus de la limite, et les scripts de comparaison ne sont pas versionnés. Pour les variantes : l'outil qui chronomètre n'a pas changé, et chaque variante a tourné à côté de son témoin. La règle prise à la lettre demande une reprise : une commande par série, si le mainteneur la veut (fiche du banc, « La règle et le choix »). |

| 2026-11-17 | La CI de fin de chantier a échoué à son premier passage ; sa correction passe par un lot de correction (`lot/P0-test-couleur`) : un implémenteur, la relecture complète, la conformité, les contrôles, la fusion dans `develop`, puis `develop` dans `main` une seconde fois. Seul le test est corrigé : l'outil de mesure n'est pas touché. | DEC-078 : toute livraison de code est relue, même petite ; DEC-089 : l'agent corrige si la CI échoue. L'outil ne lit jamais le texte du journal de Cargo, seul le test le faisait ; toucher à l'outil obligerait à reprendre les séries publiées. |

| 2026-11-17 | La CI garde `CARGO_TERM_COLOR=always`, que les contrôles locaux ne posent pas. La différence est écrite au design (§3.6) ; le test fautif fixe lui-même la couleur du build qu'il lit. | Pratique des autres projets : les workflows Rust sur GitHub posent cette variable, parce que la CI n'a pas de terminal ; en local, Cargo choisit seul. Un test ne dépend pas de l'environnement de qui le lance. Limite : si le `--color never` du test est retiré, seuls la CI ou un poste réglé de même le verront. |
