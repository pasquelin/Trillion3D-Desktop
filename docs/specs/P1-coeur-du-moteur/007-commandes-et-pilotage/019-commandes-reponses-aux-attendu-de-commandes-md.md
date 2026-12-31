# commandes — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 2/3)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

### Réponses aux « Attendu de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` » des autres designs

**`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (§13, huit points).**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | frontière = étape 1 du pas, dans le lot ; en pause, lot à zéro pas | acceptée (§5) : nœud exclusif « frontière et horloge », puis nœud parallèle « lectures de la frontière », dans le graphe du pas fixé au tour d'accord final |
| 2 | `WakeHandle::wake()` comme poignée de réveil | acceptée |
| 3 | `applied_at_tick`, `BoundaryInput { tick, track }` | acceptée (§3.5.2, §4) |
| 4 | budget pour les seules commandes des surfaces | acceptée (§5) ; le budget devient une fraction du pas (DEC-105) |
| 5 | les commandes des systèmes = paramètre de système avec un `FrameBuffer` par système et par voie | acceptée dans la forme du tour final : `DeferredWriter` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, lu par `World::drain_sent_commands` au nœud 1 du pas suivant (§4, §6) |
| 6 | une commande nomme sa piste ; les globales acceptées à la piste principale, exécutées au point de service | acceptée (§3.15), dans la forme du tour d'accord final : exécutées dans le lot de service, sur les workers |
| 7 | un script rejoué remet chaque appel à son pas | acceptée (§3.8.3) |
| 8 | `frame.set_fixed_step` remplacé par `frame.sim.rate_hz` | acceptée (§9.2) |

**`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (§13, six points).**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | `BackgroundRunner` implémenté par `JobRunner` ; `JobTask` porte la fermeture, l'annulation, la progression ; `should_yield` | acceptée (§5) |
| 2 | threads `t3dd-link-*` par `spawn_dedicated` (`Economy`, pile), un par connexion en forme A, bornés par `task.max_dedicated_threads` | acceptée (§5, §9.4 `task.dedicated_class.link`, `task.stack_bytes.dedicated.link`) ; le contrôle au démarrage du module suit la forme retenue : avec B, le point d'entrée a **un** thread dédié, qui doit rester sous `task.max_dedicated_threads` (la forme A en aurait demandé `link.max_connections` + 2 ; passe de cohérence) |
| 3 | réveil de la boucle en pause par `WakeHandle` | acceptée |
| 4 | les commandes des systèmes dans un `FrameBuffer` (`WorkerLocal` proposé) | tranché au tour final : `DeferredWriter` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, une voie par participant et une case par bloc, avec une clé d'ordre déterministe ; `WorkerLocal` n'est pas employé ici |
| 5 | `t3dd_tasks` dépend de `t3dd_command` pour déclarer `task.*` | acceptée (§9.2) : `t3dd_command` ne dépend d'aucune crate de couche 1 qui déclare des commandes, donc pas de cycle |
| 6 | ses codes du domaine `task` dans la liste fermée | acceptée : déclarés par `t3dd_tasks` avec ses commandes |
| — | la frontière en nœud exclusif, les lectures en nœud parallèle | acceptée : `NodeKind::Exclusive` (`ExclusiveTask`, `&mut` sur l'entrée) puis `NodeKind::Parallel` (`FrameTask`, une `StorageShare` tenue depuis la construction) (§5), construits par `t3dd_frame` ; le coût de la barrière attend sa mesure (`bench/ordonnanceur`) |

**`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (§13, six points).**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | `WorldAccess` défini dans `t3dd_command`, conversion vers `Any` ; lectures parallèles, écritures en série ; accès aux ressources par fermeture (`with_resource`, `with_resource_mut`) | acceptée (§4), avec les deux signatures d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.16 ; le trait se scinde en `WorldRead` (`with_resource`, `as_any`) et `WorldAccess: WorldRead` (`with_resource_mut`, `as_any_mut`), pour que le nœud de lecture, qui tient une `StorageShare`, présente aux lectures un `&dyn WorldRead` (demande ci-dessous) |
| 2 | le rédacteur de schémas lit `TypeDesc` et `FieldDesc` ; documentation au niveau « textes » seulement | acceptée (§3.3.1) |
| 3 | une seule source des noms : lecture par la réflexion (voie a) ou `serde` à côté (voie b) | tranché au tour final (point 6) : `ReflectSeed` et `ValueToSerde` dans `t3dd_reflect`, `serde_json` dessous ; `TypeDesc::default_value` exigée, refus à l'enregistrement (§3.3.1) |
| 4 | niveau « textes » dans un jeu livré : choix du projet, le catalogue le dit | acceptée (§3.3.1) ; tranché par le mainteneur (question 6, DEC-113) : les textes suivent la sortie de la préparation, inclus en « test », retirés en « production », ajustables à chaque préparation (§3.2.3) |
| 5 | `control` pour le monde vivant, `edit` pour `scene.*` ; `ObjectRef` résolu par `World::find_stable` ou par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | acceptée ; formes d'`ObjectRef` de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.8, reprises en §3.8.4 |
| 6 | commandes `alloc_free` de l'ECS : `system.enable`, `system.disable`, `component.enable`, `component.disable` sur une entité | acceptée : elles entrent dans `boundary_allocates_nothing` |

**`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (§13, huit points).**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | domaine `setting` du socle, possédé par `t3dd_settings` ; `scene.setting.*` dans `scene` | acceptée (§9.3) |
| 2 | un gestionnaire `control` ou `persist` atteint `&mut SettingsRegistry` et le publieur | acceptée dans la forme du tour final : les écritures de réglages sont `scope = global`, exécutées par le nœud S1 du lot de service, seul à écrire le registre (§3.15) ; un système ne peut pas en envoyer une (refus à la compilation, et `not_sendable_from_system` sur les chemins dynamiques, §3.5.3, §4) ; l'enveloppe d'une écriture de réglage porte le numéro de version du registre (champ `warnings`/`result` défini par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) |
| 3 | verbe `reload` | accepté (§9.3) |
| 4 | avertissements typés `setting.masked`, `setting.clamped`, `setting.module_off`, `setting.pending_reload`, `setting.lost_at_close`, `setting.module_absent_kept`, `setting.profile_replaced` | acceptée : `warnings` de l'enveloppe porte des codes `domaine.raison`, déclarés comme les codes d'erreur, dans la même liste fermée |
| 5 | mots-clés `x-t3dd-*` au rédacteur de schémas ; schéma des réglages construit une fois, en cache par empreinte | acceptée (§3.3.1) |
| 6 | le banc de parité permet d'appeler une commande par chacune des trois surfaces dans un test | acceptée : `t3dd_cli` expose aux tests un appel par surface (terminal, MCP, UTCP) sur un hôte de test ; il sert C-8 et l'aller-retour de C-9 |
| 7 | table des réglages : sources et écrivain, prises d'effet dans ses mots, `link.enabled` en double, domaine `surface` absent, un `writer` pour chacun | acceptée (§9.4) : table refaite, `link.enabled` retiré (`module.link.initial_state` avec `by_host`), `surface.*` devient `link.confirm_classes`, `http.confirm_classes`, `mcp.confirm_classes` |
| 8 | l'outil `t3dd` lie `t3dd_settings` avec ses propres sources | acceptée (§9.4) |

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`.** Tout est accordé (ci-dessus).

**`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§13, sept points).**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | `StepSink`, `UndoEntry`, la pile par document générique et `history.*` dans `t3dd_command` | acceptée (§3.8.2, tour final point 10) : la forme d'`UndoEntry` est la sienne (§4 de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`), plus `DocumentAccess`, `RecordedStep` et `NoDocuments` |
| 2 | le domaine `scene` au module `scene` | acceptée ; le mainteneur a suivi le conseil de la question 1 de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (module au choix pris par défaut, DEC-108) (§9.2, §9.3) |
| 3 | les verbes `undo`, `redo` | acceptée (§9.3) |
| 4 | `EditCtx` : source d'identifiants du contexte, état du module, monde de la piste visée, geste ouvert | acceptée (§3.8.1) ; l'état du module est une ressource du monde de la piste |
| 5 | une commande de fond dont la fin passe par la frontière et le lot de service avant de répondre | acceptée (§3.7.1, « suite interne ») |
| 6 | un `StepSink` vide sans module de documents | acceptée : `NoDocuments` (§3.8.2) |
| 7 | `expect_revision` et `expect_objects`, généraux pour toute commande `edit` | acceptée : champs de l'enveloppe d'appel, vérifiés par `DocumentAccess::check_expectations` (§3.8.2) |
| — | formes textuelles d'`ObjectRef` | acceptées telles quelles (§3.8.4) |

### Ce qui reste `[à accorder]`, et ce que chacun attend

| Point | Attend |
|-------|--------|
| la forme du point d'entrée de l'hôte (§3.1.1) | **mesurée** (bancs `prep-commandes-reveil`, `prep-commandes-socket`, `prep-commandes-compilation`) : la règle commune donne B, retenue ; le budget du réveil, la latence du réveil de B, les tampons de la socket et la classe du point d'entrée (anciennes questions 7 à 10) sont **à trancher par la mesure**, chacun avec son défaut (points M1 à M4, §13, DEC-223) ; plus rien n'attend le mainteneur |
| le coût de la barrière du nœud exclusif et du nœud de lecture (§5) | une **mesure** : `bench/ordonnanceur` (« barrière ») et `bench/commandes-latence` (« frontière ») |
| la latence de la lecture des arguments par la réflexion (§3.3.1) | une **mesure** : `bench/commandes-latence` (« lecture »), banc annoncé |
| le domaine `scene` au module `scene` (§9.2, §9.3) | **tranché** : question 1 de `006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, conseil suivi (DEC-108) ; plus rien n'attend |
| un système ne peut pas écrire un réglage (§4, §3.5.3) | **tranché** : question 6 de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, conseil suivi (DEC-108) ; le refus que ce design applique est confirmé |
| l'option `t3dd-test` du jeu qui active `descriptions` de `t3dd_reflect` (§3.2.3) | **fait** (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, cinquième passe : §3.2, §9) |
| la lecture de « ajuster module par module » (§3.2.3) | **tranché** : question A, (a), DEC-224 ; la lecture que le design code est retenue ; plus rien n'attend |
| la commande de préparation d'un jeu livré et ses deux sorties (§3.2.3) | `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` (P7) |
| la fenêtre des modules et la fédération de l'outil `t3dd` par l'éditeur (§3.2.2) | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (P3b) |
| les nœuds de la frontière construits par `t3dd_frame`, la table d'attente des enveloppes par piste | le texte de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7 (demande ci-dessous) |
| `WorldRead` sur la vue du nœud de lecture ; la ressource `BoundaryReads` | le texte d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (demande ci-dessous) |

### Demandes aux autres designs, à la suite de cette passe

| Design | Demande | Pourquoi |
|--------|---------|----------|
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`425f3ad`, §3.7) | `t3dd_frame` construit les deux nœuds de la frontière : le nœud exclusif « frontière et horloge » appelle `World::drain_sent_commands` puis `t3dd_command::apply_surface_writes` ; le nœud parallèle « lectures de la frontière » tient la `StorageShare` et appelle `boundary_read_count` (plan) et `play_boundary_reads` (exécution, avec l'échéance du budget) ; les types de ces nœuds sont à lui | sans boucle entre crates (§4) : `t3dd_command` ne nomme ni `FrameTask` ni `StorageShare` |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | une table d'attente des enveloppes par piste, réservée à la création de la piste (capacité `command.inbound_capacity`) | sortie pleine (§5) : c'est `t3dd_command` qui la tient, mais sa réservation suit la vie de la piste |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | `TrackId(u16)` défini au socle (`t3dd_base`, avec `TickIndex`) — **accepté** (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` `ee9006c`) | `BoundaryInput` nomme la piste sans dépendre de `t3dd_frame` |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | `journal.clear` en `control` : une marque de lecture, rien d'effacé — **accepté** | §3.4.1 : `journal.clear` ne détruit rien |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | le domaine `id` au singulier : `id.session_seed` — **accepté** | domaine au singulier (§9.3) |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | une métadonnée de module, « allumer ou éteindre exige `admin` », que `link` déclare — **accepté** : clé de manifeste `switch-scope = "admin"`, champ `switch_needs_admin` | §3.5.1, étape 4 ; §9.1 |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, lot L0 | la ligne `t3dd_link` de `tools/crates.tsv`, la carte régénérée, et une section « Commands » de `[workspace.dependencies]` du `Cargo.toml` racine avec les versions de §10 — **accepté** | un seul propriétaire par fichier (§14) |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, lot d'outillage | dans `xtask/**` : les commandes `dev.*` déclarées avec la macro, `cargo xtask catalog` et `cargo xtask call`, le portage de `bench/temps-de-build/measure.sh` (DEC-100) en `dev.build_time.run_series`, avec `bench/temps-de-build/**` ; dans `tools/check.sh` : l'étape `command-parity` ; la page `docs/help/en/tools/workspace-tools.md` mise à jour — **accepté** (son lot LT) | `xtask/**` et `tools/check.sh` sont à lui seul (§14) |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`15dd586`, §3.16) | `World` implémente `WorldRead` et `WorldAccess` ; la vue que le nœud de lecture construit sur sa `StorageShare` implémente `WorldRead` ; la ressource `BoundaryReads` (table de lectures, état de chaque lecture en mot atomique) est rangée dans le monde de chaque piste | §4, §5 |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (`0ccf7b2`) | rien à changer : ses noms suivent la grammaire avec les deux ajouts de §9.3 (verbe `restore`, deux sous-domaines) ; pour information, `backup.restore` étend sa règle de copie gardée à tout fichier écrit par une commande | §3.4.1 |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | déclarer le fait `os.user_data_dir` (le dossier de données de l'utilisateur, §3.4.1), à côté de `os.user_cache_dir` et `os.user_runtime_dir` — **accepté** (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.6 : faits `os.user_*_dir`, fournis par la façade, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7). Le repli que `t3dd_command` gardait en attendant (calculer lui-même le dossier) tombe au lot L7 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, qui fournit le fait ; un dossier absent reste absent, et `t3dd_command` refuse alors d'écrire (`persist.no_data_dir`) | `persist.backup_dir` ne doit pas dériver d'un cache |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (`35b7bf8`) | rien à changer : §3.15 reprend son texte ; `EditCtx::with_module_state` remplace `module_state` (fermeture) | §3.8.1 |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (DEC-110, DEC-113) | **fait** (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, cinquième passe : §3.2, §3.6, §9, table de son §13) : `project.module.list`, `project.module.describe`, `project.module.set` ; la marque à trois valeurs (`all`, `test`, `development`) ; les options `t3dd-development` et `t3dd-test` ; la clé `default-only-in`, `link` pris avec `test` ; les explications des commandes rattachées à `t3dd-test`, et dites par `check_presence` (« textes présents ou absents ») ; `check`, `check_presence` et `suggest` en `control`, puisqu'elles lancent `cargo` | §3.2.3, §3.2.2 |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`core-L7`, `005-table-des-lots.md` §4 point 20) | **accepté** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7, étape 2 ; §9, « Les réglages de `t3dd_command` » ; contenu de L7) : la façade déclare les réglages de §9.4 des domaines `command`, `job`, `event`, `session`, `script`, `gesture`, `confirmation`, `history`, `persist` dans un ensemble à côté d'`EngineCoreSettings`, les passe à `t3dd_command` à sa construction et en marche par son `settings_changed`. **Fait** aussi : le nom de l'ensemble, `CommandCoreSettings`, et les deux points d'entrée de ce design, `CommandSettingsValues` passée à `RegistryBuilder::new` et `Registry::apply_settings` (§4), sont écrits dans `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7 et §9 | `t3dd_settings` dépend de `t3dd_command` : le registre ne peut pas déclarer ses réglages lui-même (§9.4) |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`core-L7`, `005-table-des-lots.md` §3.3) | créer vides, dans `examples/p1-simulation`, les fichiers de `commandes-L8` : `tests/commands_end_to_end.rs` et `tests/shipped_outputs.rs` et `scripts/commandes-demo.jsonl` : **fait**, les trois sont dans la table de L7 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (§14) | `core-L7` possède l'exemple (§14) |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | nommer `CommandCoreSettings` à côté d'`EngineCoreSettings` dans « Qui peut déclarer » (§3.3) et dans les tests de C-9 qui parcourent les ensembles de la façade | §9.4 |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`frame-L3`) | le nœud 1 remplit `BoundaryInput::budget` (budget de la frontière, délai de `busy`) depuis la dernière version de réglages appliquée au monde de la piste : l’étape 1c vient après `apply_surface_writes`, donc une version appliquée au pas k vaut pour la frontière du pas k+1 | les deux réglages `track` de §9.4 |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (P3b) | la fenêtre des modules (DEC-110) avec les gestes de §3.2.2 ; la fédération de l'outil `t3dd` dans le registre de l'éditeur (catalogue de l'outil, exécution en processus enfant, en travail de fond) ; le choix de la sortie à la préparation d'un jeu livré, qui appelle la commande de P7 | §3.2.2, §3.2.3 ; l'interface n'appelle que des commandes (§3.10) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` (P7) | exigence : la commande de préparation d'un jeu livré propose les deux sorties « test » et « production », argument `output` sans défaut, avec essai à blanc (modules présents, textes, poids publié) ; elle construit le jeu seul, au profil « jeu livré », avec `t3dd-test` seule en « test » et sans option en « production » (§3.2.3) ; elle lance `project.module.check_presence` sur le binaire produit et rend son verdict | DEC-113 |

**Les trois demandes de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (`379ff38`, §13).**

| # | Demande | Réponse |
|:---:|---------|---------|
| a | un pas d'annulation peut répondre « à suivre » pour défaire une très grosse édition en plusieurs fois | **accepté** : `UndoProgress::Continue`, suite interne à la frontière suivante, un seul pas (§3.8.2) |
| b | une borne totale de l'historique dérivée de `memory.allowed_bytes` | **accepté** : `history.max_total_bytes`, tenue par le nœud S5 de chaque piste (§3.8.2, §9.4) |
| c | une suite interne porte un tampon par déplacement, sans copie ni allocation | **accepté** : valeur possédée de taille fixe rangée dans l'entrée de la file (§3.7.1) |

### À trancher par la mesure (DEC-223, 2026-11-19)

Le mainteneur valide ce design sans attendre ses mesures (DEC-223). Chaque point qui dépend d'une
mesure a ici **le défaut que le design prend en attendant** — l'option la plus probable d'après
les mesures et les essais déjà faits —, **le banc qui tranchera** et **la règle qui choisira** :
l'option plus rapide au-delà du bruit l'emporte, sans seuil relatif ; un écart dans le bruit garde
le défaut et se remesure ; quand chaque option gagne sur un point, on les combine (DEC-103,
DEC-130). Un p99 ne se juge pas par la règle du bruit, qui se calcule sur des médianes : il se juge
contre un budget absolu (§6). Une mesure faite sur la machine du moment ne vaut que pour elle
(DEC-148). Partout où c'était possible, le défaut est un **réglage déclaré** (DEC-105) : changer
d'option sera un changement de valeur, par amendement, pas une réécriture. Aucun point ne retient un
lot : chaque lot code le défaut.

| # | Point | Défaut pris en attendant | Banc qui tranchera | Règle qui choisira | Ce que coûte un changement |
|---|-------|--------------------------|--------------------|--------------------|----------------------------|
| M1 | coût du réveil côté frame (ancienne question 7 ; §5, §6) | `mio::Waker::wake` appelé par la frontière, une fois par pas au plus et seulement quand une réponse attend ; budget absolu **5 µs au p99**, aujourd'hui **manqué** (11,8 µs à 120 réveils par seconde, machine chargée) | `prep-commandes-reveil` remesuré au calme (la série de nuit déjà prête, DEC-223) ; puis `bench/commandes-latence`, partie « réveil », sur le vrai code (`commandes-L9`) | budget absolu, comme `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` TM-5 : tenu ou **manqué**, écrit avec son chiffre ; un budget manqué au calme revient au mainteneur avec la mesure ; entre moyens sûrs, sans verrou ni allocation, le plus rapide au-delà du bruit sur les médianes l'emporte (DEC-103, DEC-130) ; dans le bruit, `mio::Waker` reste ; un `unsafe` n'est jamais pris sans dossier ni mainteneur (DEC-083, DEC-086) | un autre moyen : la seule `OutboundWaker` de `t3dd_link` |
| M2 | latence du réveil de la forme B au-delà de 100 µs au p99 (ancienne question 8 ; §3.1.1) | **forme B** ; l'aller-retour d'une commande `frame_boundary` (≤ un pas plus 500 µs au p99, §6) se mesure à côté | `prep-commandes-reveil` remesuré au calme ; `bench/commandes-latence`, aller-retour `frame_boundary` (`commandes-L9`) | budget absolu de **100 µs au p99** pour la latence du réveil, aujourd'hui **manqué** par B (214 / 311 / 123 µs à 60 / 120 / 1 000 réveils par seconde, machine chargée) : tenu ou manqué, écrit avec son chiffre ; manqué au calme, il revient au mainteneur avec la mesure ; entre formes qui tiennent l'aller-retour `frame_boundary` (≤ un pas plus 500 µs au p99), la plus rapide au-delà du bruit sur les médianes l'emporte (DEC-130) ; dans le bruit, B reste | un lot de `t3dd_link` seul : la frame ne voit que deux files et `OutboundWaker` (§5) |
| M3 | tampons de la socket de domaine Unix à 64 Kio (ancienne question 9 ; §3.1.1, §3.9.1) | socket de domaine Unix (le pair vérifié, §3.9.1), **tampons agrandis** à l'ouverture : `link.socket_buffer_bytes` = 256 Kio (§9.4), borné par le maximum du système lu au démarrage | `prep-commandes-socket` (b), forme B, 64 Kio, remesuré avec le réglage à 0 (tampons du système), 64 Kio, 256 Kio et 1 Mio, TCP publié à côté | la valeur la plus rapide au-delà du bruit sur les médianes ; dans le bruit, 256 Kio reste ; Unix reste quel que soit l'écart avec TCP, publié (la sécurité le demande, §11) | une valeur de réglage |
| M4 | classe du fil du point d'entrée quand tous les cœurs sont pris (ancienne question 10 ; §5, §9.4) | `task.dedicated_class.link = economy` (`prompt` sous Windows, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.4 ; sur cœurs libres, `standard` a réveillé B plus lentement : 681 à 1 772 µs au p99 contre 123 à 311) | `prep-commandes-reveil`, série « cœurs saturés » avec le réveillé en `standard` (réglage du banc déjà écrit), au calme | la classe dont le p99 cœurs saturés tient un pas (8,3 ms au défaut de 120 pas par seconde) ; si les deux le tiennent ou le manquent, la plus rapide au-delà du bruit sur les médianes ; dans le bruit, `economy` reste | une valeur de réglage |
| M5 | classement de `command.search` (T-PIL-6 ; §3.12.2 ; questions du banc `prep-commandes-recherche`) | BM25F (nom 2, `summary` 1,5, `details` 1, exemples 1 ; `k1` 1,2, `b` 0,75), pluriel ramené au singulier, courte liste de mots écartés, table de synonymes qui élargit la requête ; tout en réglages (`command.search.*`, §9.4) | `prep-commandes-recherche` : avant la porte, BM25 seul sur le catalogue tiré des designs (publié, ne tranche rien) ; **après `commandes-L9`**, le vrai `command.search` sur le vrai registre, premier jeu puis **second jeu** d'intentions | verdict : la bonne commande dans les trois premiers pour au moins 48 intentions sur 50, sur le catalogue réel et sur le synthétique ; sinon le classement est amendé, jamais le mode `search` ; chaque choix contre son autre option, jugé sur le **premier** jeu (le second ne sert qu'au verdict final, jamais au réglage) : les rangs sont déterministes (aucun bruit), l'option qui place plus d'intentions dans les trois premiers l'emporte, l'égalité garde le défaut | des valeurs de réglages (la table livrée n'est jamais réglée sur les intentions) |
| M6 | prise de domaine Unix ou TCP sous Windows (§3.1.1, §3.17) | `link.local_transport = unix_then_tcp` : `uds_windows`, TCP en repli | `prep-commandes-socket-windows`, quand une machine Windows existe (conçu, non mesuré) | celle de `prep-commandes-socket` (b), sur les médianes ; la sécurité départage à égalité | un fichier de plateforme (valeur du réglage) |
| M7 | les budgets de §6 et du code du moteur : frontière vide (≤ 50 ns), routage (≤ 2 µs), `describe` (≤ 5 µs), gel du catalogue de 1 000 commandes (≤ 20 ms), index (≤ 96 octets par commande), allers-retours `immediate` et `frame_boundary`, lecture des arguments par la réflexion (≤ 20 µs pour 1 Kio, §3.3.1), plan nul du nœud de lecture (§5), coût de la porte en solo (§3.16), barrière (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) | le code tel qu'écrit, sous ces budgets proposés | `bench/commandes-latence` (`commandes-L9`), `bench/session-solo` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §12), `bench/ordonnanceur` | un budget manqué est un défaut, corrigé avant de rendre le lot (DEC-080) ; une autre forme plus rapide au-delà du bruit remplace celle en place | selon le défaut ; jamais le format ni l'API |
| M8 | les réglages marqués `to_measure` au §9.4 : `command.boundary_budget_permille`, `command.inbound_capacity`, `command.outbound_capacity`, `command.play.max_per_second`, `command.play.max_lead_ms`, `event.ring_capacity`, `history.max_bytes`, `history.max_total_bytes`, `task.stack_bytes.dedicated.link`, `cli.timeout_margin_ms`, `command.search.synonyms` | la valeur écrite au §9.4, avec sa raison | le banc que nomme chaque ligne (`bench/commandes-latence`, `bench/scene-document`, `prep-commandes-recherche`) | la valeur que la règle de la ligne donne ; sinon celle en place | une valeur de réglage |
| M9 | l'éditeur pilote un jeu lancé, flux d'état à la cadence du jeu (P8, §3.1.1) | forme B | le banc de la spec de l'éditeur complet, en P8 | si B ne tient pas son débit, la forme C | un lot de `t3dd_link` seul |

**Ce que la mesure ne retient pas.** La forme B et les pages MCP pré-sérialisées sont **retenues**
par leurs bancs (§3.1.1, §3.12.2) ; `schemars` hors du moteur aussi (§3.3.1). Ils ne sont pas à
trancher.

**Les questions du banc `prep-commandes-recherche`, tranchées** (sa fiche,
`bench/prep-commandes-recherche/README.md`, « Questions pour l'architecte » ; le banc est écrit, pas
mesuré) :

| # | Question du banc | Réponse |
|---|------------------|---------|
| 1 | les résumés anglais écrits par l'auteur des intentions : les garder avant la porte, les faire réécrire par un autre agent ? | **gardés tels quels**, publiés avec leur réserve (le banc l'écrit déjà) ; ils ne sont pas réécrits : la lecture d'avant la porte ne tranche rien ; le verdict se lit après `commandes-L9`, sur les vrais `summary` du registre, écrits par les implémenteurs des lots qui déclarent les commandes, à qui l'on dit de ne pas lire `bench/prep-commandes-recherche/data/` |
| 2 | le second jeu de 50 intentions : qui l'écrit, où le garder hors de la vue de l'auteur de la table ? | **un agent neuf**, qui n'écrit ni la table, ni le classement, ni le premier jeu ; il le committe seul sur une branche à lui (`lot/P1-recherche-second-jeu`), que personne d'autre ne lit, et seule son **empreinte** entre dans `develop` avant que la table soit écrite ; la branche est fusionnée après le gel de la table, empreinte vérifiée ; il ne sert qu'à la vérification finale, jamais au réglage |
| 3 | qui écrit la table de synonymes, et quand ? | **un agent neuf** qui n'a écrit ni les intentions ni le classement, dans le lot `commandes-L10` (§14), après la fusion de `commandes-L1` et après le gel des deux jeux d'intentions ; il lit le vrai catalogue, jamais les intentions ; d'ici là, la table livrée est vide et les parties du banc qui en dépendent restent bloquées |
| 4 | racine, mots écartés, BM25F, sens de la table | **écrits** au §3.12.2 et au §9.4, chacun réglable, à trancher par la mesure (M5) |
| 5 | `project.validate` et les commandes `dev.*` dans le catalogue réel ? | **`project.validate` oui** : c'est une commande de l'outil `t3dd` (DEC-188), que l'agent d'un auteur de jeu voit dans le catalogue fédéré ; **`dev.*` non** pour le verdict : elles n'existent que dans le dépôt du moteur (outillage du dépôt, §9.3), pas dans un projet de jeu ; une lecture avec elles se publie à part, pour information. Après `commandes-L9`, le vrai registre fédéré tranche de lui-même |
| 6 | le classement de référence écrit par l'auteur des intentions | **accepté** avant la porte : formule publique, paramètres usuels, et ce n'est pas le classement jugé ; le verdict porte sur `command.search`, écrit par l'implémenteur de `commandes-L1`, un autre agent |

