# P1 — Lots de code : table, ordre, conflits, consignes

> Pour l'agent qui conduit le chantier. Rédigé le 2026-11-17 par un architecte, à partir du
> §14 « Découpage en lots » des sept designs de P1 (tous `SOUMIS`, aucun `VALIDÉ`), du §14 de
> `docs/design/workspace.md` (passes du lot LT), de `docs/plan/P1-coeur.md`, de
> `docs/agents/README.md` (« Règles de parallélisme ») et de `docs/plan/ETAT.md`.
> **Mis à jour sur les designs du commit `154fa75`.** `e26283b` a fermé les 24 incohérences
> de la première version (`6d459c3`), `db22750` les 14 de la deuxième (`82d71a7`), `154fa75`
> les trois de la troisième (§4.3) : plus aucune n'est ouverte. Ce document ne change aucun
> design : là où un §14 se tait ou se contredit, il le dit.
> **Mis à jour le 2026-11-18 pour DEC-136** (tout est multijoueur par défaut, et sa précision
> par le mainteneur : un jeu solo retire les modules du réseau et du serveur et ne paie rien
> pour eux), sur les §14 amendés des sept designs : **quatre lots neufs** (`ecs-L10`, `ecs-L11`,
> `frame-L9`, `frame-L10`), **une passe neuve** (`core-LT7`) et des contenus complétés, marqués
> « DEC-136 » dans les tables (§4.4) ; repris le même jour sur la relecture de conformité
> (aucune boucle entre lots, vagues et comptes refaits).
> **Mis à jour le 2026-11-18 pour la seconde passe d'amendement** (études de P1 et des chantiers
> suivants, DEC-142 à DEC-184, étude du son) : contenus, tests et dépendances des sept designs, sur
> les §14 amendés de `core.md`, `ordonnanceur.md`, `frame.md` et `workspace.md` et sur ce que
> l'architecte de `ecs.md`, `scene.md`, `commandes.md` et `reglages.md` a transmis ; **un lot neuf**
> (`scene-L10`, la fusion des scènes, DEC-143) ; marques « seconde passe » dans les tables ; bancs
> préparatoires nouveaux au §1.8 ; vagues et comptes refaits (§2.2, §2.3, §4.5).
> **Mis à jour le 2026-11-18 pour la troisième passe d'amendement** (études de l'audio, de l'interface,
> des grands mondes, des effets, du code de jeu, de l'éditeur et de l'export web, DEC-185 à DEC-215) :
> aucun lot neuf ; contenus, tests et trois dépendances nouvelles, marqués « troisième passe » ; bancs
> `prep-panne-systeme` et `prep-monde-cle` au §1.8 ; vagues recalculées, inchangées (§2.2, §2.3, §4.5,
> points 77 à 82).
> **Mis à jour le 2026-11-19 pour la passe de cohérence** (`ordonnanceur.md`, `frame.md` et `ecs.md`
> au commit `fbc4886`, puis `7875b83` pour les domaines `task.*` et `setting.*` ; `core.md`,
> `commandes.md`, `reglages.md`, `scene.md`, `workspace.md` au commit `2fac2a7` ; accords entre
> designs au commit `11d31d1` ; contre-relecture de l'exécution : `67ce740` pour `core.md`, `commandes.md`, `reglages.md`, `40f6081` pour `ordonnanceur.md`, `frame.md`, `ecs.md`) : aucun lot neuf, aucune dépendance neuve entre lots ;
> contenus de `core-L1`, `core-L6`, `core-L0b`, `commandes-L3`, `commandes-L4`, `core-LT2` et
> `core-LT3` complétés, marqués « passe de cohérence » ; vagues inchangées.

Règles qui s'appliquent à tout ce qui suit :

- **DEC-107** : aucun lot d'un design ne part avant que ce design porte `Statut : VALIDÉ`.
  Un lot qui dépend d'un lot d'un autre design attend en plus la fusion de ce lot.
- **DEC-106** : jamais plus de cinq sous-agents en même temps — implémenteurs, agents de
  mesures, de conformité, relecteurs compris.
- **DEC-082, DEC-089** : un arbre part du dernier `develop` ; un lot qui ne dépend pas du
  code du précédent n'attend pas sa relecture ; les lots se fusionnent un à un ; seuls la
  ligne `members` du `Cargo.toml` racine et `Cargo.lock` se raccordent à la fusion.
- **DEC-121** : chaque relecture complète se lance dans Claude Code par le mainteneur.
- Les bancs se **mesurent** un à un sur la machine, jamais pendant un autre banc ; ils
  peuvent s'**écrire** en parallèle.
- Les bancs préparatoires de chaque design sont mesurés avant sa validation (DEC-107) :
  les dépendances « réponses de `prep-…` » des §14 sont tenues dès qu'un design est `VALIDÉ`.
- **`[workspace.dependencies]` n'a que deux auteurs en P1** : `core-L0` (sections
  « Foundation » et « Commands ») et `core-L0b` (une section par autre design). Aucun autre
  lot, ni l'agent qui conduit, n'y écrit (`core.md:2649`, `core.md:2710-2712`).
- **Une dépendance de chemin vers une crate qui n'existe pas encore ne compile pas.** Les
  crates du squelette de P0 existent toutes (vides) ; les six crates neuves de P1
  (`t3dd_collections`, `t3dd_journal`, `t3dd_module`, `t3dd_project`, `t3dd_link`,
  `t3dd_settings_macros`) n'existent qu'après la fusion du lot qui les crée. Un manifeste qui
  en nomme une attend ce lot (§4.2, point 26, fermé dans les designs) ; un manifeste qui n'attend
  pas ce lot ne la nomme pas, et le lot qui l'attend ajoute **sa seule ligne** : deux exceptions
  écrites, `scene-L7` pour `t3dd_module` et `reglages-L2` pour `t3dd_settings_macros` (§3.1).

Notation : `core-L3` = lot L3 de `docs/design/core.md`. Préfixes : `core`, `commandes`,
`ordonnanceur`, `ecs`, `frame`, `reglages`, `scene`. Branche d'un lot :
`lot/P1-<préfixe>-<L#>` ; passe de LT : `lot/P1-core-LT<n>`. Les colonnes « Dépend de »
reprennent les §14 tels quels : ce document n'y ajoute plus rien.

---

## 1. Table des lots

**67 lots** dans les sept designs : `core` 12 (L0, L0b, L1 à L9, et LT livré en **sept
passes**, LT1 à LT7), `commandes` 9, `ordonnanceur` 7, `ecs` 11, `frame` 11, `reglages` 6
(son L5 n'est pas un lot : c'est une demande à LT5), `scene` 11 (depuis la seconde passe,
`scene-L10`, la fusion). Neuf sont des lots de
bancs, écrits par un agent de mesures (`core-L9`, `commandes-L9`, `ordonnanceur-L6`,
`ecs-L9`, `ecs-L11`, `frame-L8`, `frame-L10`, `reglages-L7`, `scene-L9`). Avec les sept passes
de LT, **73 lancements**. Plus aucune inscription n'est faite par l'agent qui conduit.

### 1.1 `core.md` (§14)

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `core-L0` | les six crates neuves de P1 inscrites ; sections « Foundation » et « Commands » de `[workspace.dependencies]`, `serde` comprise, en **remplaçant** `serde`, `clap`, `rmcp`, `schemars` ; seconde passe : la version de `mimalloc` qui embarque la dernière 3.x (DEC-154), `memmap2` (T-CPU-9), `bytemuck` avec `derive` ; pour `commandes.md` : `rmcp = "=3.11.0"`, `uds_windows` (cible Windows seulement), `clap_complete = "=4.6.12"` avec `unstable-dynamic` ; `arc-swap` 1.9.5 hors du workspace (banc) ; **troisième passe** : les profils `[profile.game-release]` (`panic = "unwind"`, DEC-204) et `[profile.web-release]` (`panic = "abort"`, DEC-211, DEC-215), `workspace.md` §15.18 | `tools/crates.tsv` (six lignes), `docs/architecture/crates.md` (régénéré), sections « Foundation » et « Commands » du `Cargo.toml` racine | `core.md` **et** `commandes.md` validés ; `lot/P1-toolchain-1-100` (fusionné, `51d4770`) ; réponses de `prep-memoire`, complément B1 (seconde passe : la version de mimalloc) | résolution et `cargo-deny` refaits en Rust 1.100 ; `tools/check.sh` passe | contrôles |
| `core-L0b` | les clés de `ordonnanceur`, `ecs`, `frame`, `reglages`, `scene`, une fois chacune (`syn`, `quote`, `proc-macro2`, `toml_edit`, `atomic_refcell`, `gdt-cpus`, `objc2`…, `toml_parser`, `toml_writer` épinglés sur `toml_edit`) ; **passe de cohérence** : `ryu` 1.0.23, sans option, dans la section « Scene » (DEC-221 : les `f32` de scène ; `zmij` reste pour le reste) ; seconde passe : `rustix` (option `thread`) pour `ordonnanceur.md` (Linux) et `frame.md` (Linux et Android, `FutexDeadlineWaiter`), une seule clé, dans la section « Scheduler » ; la section « Frame » n'en ajoute pas | sections « Scheduler », « ECS », « Frame », « Settings », « Scene » du `Cargo.toml` racine | `core-L0` ; **les sept designs validés** | aucune clé écrite deux fois ; `cargo-deny` ; `tools/check.sh` | contrôles |
| `core-L1` | handles, `StableId`, `IdSource`, temps, `UtcClock`, `TickIndex`, `TrackId`, `PlayerId`, `ModuleName` (DEC-136), erreurs, `EncodedArgs`, `ErrorMessage` ; **seconde passe (DEC-181)** : `Rate`, `RationalTime`, `Timecode`, `WallTime`, `ColorSpace`, `PhotometricUnit` ; `AssetId` (T-IO-3 ; réexporté par `t3dd_ecs::identity`) ; **troisième passe** : `ExtensionApiVersion`, `ExtensionApiRange`, `ExtensionTrust` (DEC-209), `extension_types_text_stable` ; **passe de cohérence** : `HostKind`, `HostProfile`, `HostSet` et `KnownModule`, formes de donnée sans comportement que `t3dd_command`, `t3dd_settings`, `t3dd_module` et `t3dd_engine` reçoivent d'ici (plus de boucle entre `t3dd_command` ou `t3dd_settings` et `t3dd_module`, `core.md` §4) | `crates/t3dd_base/**` | `core-L0` ; réponses de `prep-temps-rationnel` | tests de §12 ; une seule dépendance tierce, `quanta` (Q-D1 de `prep-memoire`, écart écrit dans `core.md`) ; seconde passe : `rate_instants_exact_over_a_day`, `timecode_drop_frame_roundtrip` et les autres de `core.md` §12 ; `asset_id_text_roundtrip`, `name_key_grammar_and_bounds` (`NameKey`, seconde passe) | tests de la crate |
| `core-L2` | nos types de maths sur glam, séries `wide` (DEC-123), quatre méthodes réécrites (DEC-122) ; DEC-136 : fonction aléatoire à compteur, garanties de l'option `deterministic` ; seconde passe : largeur des lots figée et `mul_add` des séries interdit sous `deterministic` (T-CPU-13) ; **troisième passe** : `WorldAffine` et `camera_relative`, la seule réduction vers `f32` (T-MON-2) ; le module `draw`, Philox 4×32-10, le seul générateur (T-MON-7, T-EFX-25) ; `camera_relative_error_bounded`, `counter_random_matches_fixture` sur les valeurs publiées, `counter_draw_order_independent` | `crates/t3dd_math/**` | `core-L0` ; `prep-maths` et sa rotation | règles de §3.11 ; exactitude ; aucune dépendance vers `trillion3d-math` ; `deterministic_has_no_mul_add` | tests de la crate ; banc à `core-L9` |
| `core-L3` | allocateur global, arènes, `FrameBuffer`, `Pool`, étiquettes, lectures de la machine, pression, `counting` ; **seconde passe** : allocateur par cible (`memory.allocator`, DEC-153), `DirectBuffer` (T-CPU-9, gardé selon B3), pré-chauffage (T-CPU-10), grandes pages en réglage éteint (T-CPU-7) ; **troisième passe** : faits `memory.returns_to_system`, `device.class` ; `memory.budget_bytes`, `memory.budget.class_cap_bytes` ; `memory_budget_follows_device_class`, `allocator_trim_refused_where_memory_never_shrinks` | `crates/t3dd_alloc/**` | `core-L1` ; `prep-memoire` | tests de §12 ; E0521 ; lectures sur la CI des trois systèmes ; `rules_hold_on_4_16_64_kib_pages`, `huge_page_advice_reported` (T-CPU-16) | tests, doc `compile_fail` |
| `core-L4` | crate `t3dd_collections` entière ; **troisième passe** : `spsc_round_trip_returns_ownership` (T-AUD-2) | `crates/t3dd_collections/**` | `core-L0`, `L1`, `L3` | tests ; `loom` de `SequencedRing` ; zéro allocation des files ; seconde passe : `spsc_ring_never_waits_nor_allocates` (la file du fil du son) | tests de la crate |
| `core-L5` | crate `t3dd_journal` entière, réveil armé ; seconde passe : sujet facultatif d'un enregistrement (DEC-144) | `crates/t3dd_journal/**` | `core-L4` | « journal sans allocation » ; `journal_subject_roundtrip` | tests ; banc à `core-L9` |
| `core-L6` | crate `t3dd_module` entière (dont `PresentModule::hosts`, DEC-136 ; `KnownModule` et `HostSet` sont à `core-L1` depuis la passe de cohérence) ; tests `module_change_waits_for_graphs`, `stopped_module_node_plans_nothing` ; branchement des réglages demandé par `reglages.md` (S3, copies publiées, annuaire) ; seconde passe : clé `needs`, état `Blocked` d'un module et sa relecture (DEC-142) ; **troisième passe** : clé `reloadable`, `LoadFingerprint`, liste de ce qu'un module a inscrit vidée après `stop` (DEC-203) ; `module_restart_leaves_nothing`, `declare_replays_identically`, `load_fingerprint_mismatch_refused_readably` | `crates/t3dd_module/**` | `core-L1`, `L4` ; `reglages-L1` ; `ordonnanceur-L4`, `ecs-L6`, `frame-L3`, `commandes-L2`, `reglages-L2` | ordre (100 lancements), échec, module éteint, les deux tests ; `blocked_module_says_why` | tests de la crate |
| `core-L7` | façade `t3dd_engine` : faits, réglages de couche 0 et `CommandCoreSettings` (dont `command.play.*`, DEC-136), création de l'ordonnanceur, attache du conducteur, commandes ; `engine.role`, ses refus et la création des pistes d'un rôle par commande, sans type d'une option (DEC-136) ; option `multiplayer-test` de l'exemple ; **l'exemple** : il le crée, le branche, crée vides les fichiers des autres lots (§3.3) ; tests C-2 bloquants ; seconde passe : `job.checkpoint_dir`, `job.checkpoint_kept`, `command.search.synonyms` dans `CommandCoreSettings` ; **troisième passe** : le fournisseur du fait dérivé `cpu.throttled` (lu de `t3dd_tasks`) ; faits `host.caller_may_wait`, `device.class`, `clock.resolution_ns` (lu une fois au démarrage) et `memory.copy_saturation_threads` (mesuré par la boucle, rangé par machine) publiés ; fournisseur de fils choisi à la création de l'ordonnanceur | `crates/t3dd_engine/**` ; `examples/p1-simulation/Cargo.toml`, `src/main.rs`, `README.md`, `src/engine_modules.rs`, `tests/alloc_frame.rs`, `tests/alloc_per_task.rs` ; entrée de l'exemple dans `members` ; les coquilles jusqu'à sa fusion | `core-L5`, `L6`, `L8` ; `ordonnanceur-L5` ; `frame-L3` ; `commandes-L3` | C-2 (les deux tests) sur `p1-simulation` ; `check_presence` ; taille de l'annuaire ; `engine_role_needs_what_it_needs` | `tests/alloc_frame.rs`, `tests/alloc_per_task.rs` |
| `core-L8` | crate `t3dd_project` (logique des `project.*`) ; marque de construction avec l'état des options `rollback`, `paired-tracks`, `replication` (DEC-136) ; **seconde passe** : `project.vcs.generate`, `project.vcs.status`, la préparation git de `project.create` (DEC-145), la ligne de l'allocateur par cible (DEC-153), manifeste rangé ; `.gitignore` avec `.t3dd/`, `.gitattributes` avec `merge=t3dd` pour `*.scene.toml`, `*.scene/**/*.toml`, `settings/**/*.toml` et `eol=lf` ; **troisième passe** : la liste générée calcule l'empreinte de chargement de chaque module | `crates/t3dd_project/**` | `core-L0`, `L1`, `L4` (pas l'outil `t3dd`) | jeu d'essai avec et sans un module, trois sorties ; gestes de la fenêtre des modules ; `build_mark_reports_multiplayer_options` (sur le jeu d'essai, l'exemple n'existant pas encore) ; `project_create_prepares_git`, `vcs_generate_is_idempotent`, `vcs_prepare_off_writes_nothing`, `lfs_missing_is_reported`, `module_manifest_lines_sorted`, `allocator_line_follows_target` | tests de la crate |
| `core-L9` | cinq bancs de ce design, dont `bench/pool` (DEC-129) ; seconde passe : B2 et les tampons directs dans `bench/alloc-frame`, B4 (centiles) dans `bench/journal`, B6 (handle de 32 bits) dans `bench/pool`, étalonnage de l'horloge par plateforme dans `bench/demarrage` | `bench/alloc-frame/**`, `bench/journal/**`, `bench/maths-enveloppe/**`, `bench/demarrage/**`, `bench/pool/**` | `core-L7` ; `frame-L7` | chiffres et seuils de §12 publiés | bancs, agent de mesures |
| `core-LT` | outillage, sept passes (table ci-dessous) | `xtask/**`, `tools/check.sh`, `tools/check-conformite.sh` (entier, section « Licences » comprise), `tools/conformity/**`, `crates/t3dd_profiling/**`, `bench/temps-de-build/**`, `docs/manual/workspace-tools.md`, `.github/workflows/ci.yml`, `bench/shared/**`, entrées `bench/shared` (LT2) et `tools/conformity` (LT4) de `members`, tests de listes des projets de `bench/` | amendement validé de `docs/design/workspace.md` ; `core-L0` ; par passe, ci-dessous | contrôles de §12 ; chaque étape dans `tools/check.sh --help` et dans la CI | étapes de `tools/check.sh` |

Passes de LT (`core.md` §14, `workspace.md` §14, qui nomme les sept depuis la seconde passe ; LT7 née de DEC-136), jamais deux à la fois :

| Passe | Contenu | Dépend de |
|-------|---------|-----------|
| `core-LT1` | contrôles de §3.6 (dont le programme serveur, DEC-136, `server_graph_refuses_client_module`), features propres à une plateforme (DEC-117), `instrumentation-on-demand` ; seconde passe (`workspace.md` §15.17) : puits de la plateforme réservé, compteurs à domaine, `cargo check` du socle pour iOS et Android, contrôle `needs` ; **troisième passe** : crates de mécanique avec manifeste de module, crates d'effets jamais sur un serveur, crates de l'éditeur jamais dans un jeu, étape `web-target` (compilation pour `wasm32-unknown-unknown` et analyse statique par clippy, `disallowed_methods`), contrôle `toolchain-isolation` (`workspace.md` §15.18) | `core.md` et `workspace.md` validés ; `core-L0` |
| `core-LT2` | `bench-runner` (`bench/shared`) membre du workspace, listes de variables uniques, `dev.build_time.run_series` (fin de `measure.sh`), étape `bench` en Rust ; seconde passe : séries de T-BUILD-4 (`--timings`, `wild` documenté) ; **passe de cohérence** : la charge permise de `bench-runner` devient la règle dérivée de `dev.bench.load_limit_percent` (niveaux de cœurs lus sur la machine, 400 % n'est que l'exemple du M2 Max ; `workspace.md` §15.12, §15.19), écrite une fois et lue aussi par `dev.build_time.run_series`, test `load_limit_rule_on_synthetic_machines` | `core-LT1` ; `serde_json` (par `core-L0`) ; **la fusion de tous les lots de bancs préparatoires de P1** (`workspace.md` §14, §15.5) |
| `core-LT3` | commandes `dev.*` par la macro, `catalog`, `call`, `dev.math_api.check`, `dev.math_usage.measure`, étapes `command-parity` et `math-api` ; **passe de cohérence** : le réglage `dev.bench.load_limit_percent` déclaré avec son défaut dérivé (la même règle que `core-LT2`) | `core-LT2` ; `commandes-L1`, `L2` |
| `core-LT4` | conformité en Rust (`dev.conformity.check`, paquet `tools/conformity` et son entrée de `members`), reports d'`ETAT.md`, corpus ; suppression de `tools/check-conformite.sh` | `core-LT3` ; `core-L0b` (`toml_parser`, `syn`) ; réponses A1, A2, A6 de `workspace.md` |
| `core-LT5` | `dev.hardcoded.check`, étapes `hardcoded` (bloquante) et `settings-coverage` | `core-LT4` ; `reglages-L1` à `L4` |
| `core-LT6` | étape `module-presence` sur `p1-simulation` (dont, DEC-136, la marque de l'exemple sans options) ; **troisième passe** : étape `game-release` (`p1-simulation` en `--profile game-release`, trois systèmes) ; `code_reload` refusé dans un jeu préparé | `core-LT5` ; `core-L7`, `L8` ; `commandes-L6` (`t3dd_cli`) |
| `core-LT7` | **DEC-136** : étape `multiplayer-options` : `t3dd_command`, `t3dd_ecs`, `t3dd_frame` construits et testés sans option, avec chacune, avec toutes ; `p1-simulation` avec et sans `multiplayer-test` ; décrite depuis la seconde passe dans `workspace.md` §14 ; seconde passe : étapes `toml-1-0` (`tomllib` de Python épinglé, outil de contrôle seulement, DEC-189) et `scene-canonical` (la lecture des fichiers d'or de `scene-L1` par `tomllib` est jouée par `toml-1-0`, hors de `cargo test`) ; étape `xarch-identity` (demande d'`ecs.md`, B5 `prep-ecs-xarch`) : le test d'identité joué sur arm64, x86-64 et `wasm32-wasip1` sous `wasmtime`, outil de CI jamais lié ; **troisième passe** : étape `ecs-options` (`cell-key-128`, `full-photo`) | `core-LT6` ; `commandes-L1`, `ecs-L10`, `frame-L9` ; `scene-L7`, `reglages-L6`, `commandes-L6` (seconde passe) |

### 1.2 `commandes.md` (§14)

Pas de L0 : son squelette est dans `core-L0`.

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `commandes-L1` | `t3dd_command` : registre, porte, frontière, files, travaux, événements, relevé, scripts, `replace_files`, historique générique, `WorldRead`, `WorldAccess`, `SystemSendable`, `SentCommandSink`, `BackgroundRunner`, `CommandSettingsValues`, `apply_settings` ; DEC-136 : estampille des commandes de jeu, joueurs (`PlayerTable`) et liaisons, contrôles du nœud 1 (table des actions datées, tri sur place, doublons par `(player, source, seq)`), liste blanche de l'origine `network`, commandes `play.*` ; `PlayLog` sous l'option `rollback`, `PairQueue` sous `paired-tracks` ; **seconde passe** : entiers de 64 bits, `untrusted`, catalogue par connexion, `catalog_to_openapi`, `RESERVED_DOMAINS`, verbes `merge` et `move`, commandes reprenables (`resumable`), `TimeBase` et cible à quatre formes (pas, temps de séquence, échantillon du son, code temporel), codes neufs (tests : `commandes.md` §14) ; `AudioSample { clock, at: RationalTime }`, propriétaires des domaines réservés (`debug` possède `inspect`, `trace`, `replay`) ; tests `sample_rate_mismatch_refused`, `extra_domain_owned_by_its_module` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `StorageBackend`, `StoragePath`, `NativeFiles`, `MemoryStorage`, `persist` derrière le trait, `caller_may_wait` injecté à la construction du registre (la façade `core-L7` le passe, une doublure le donne dans les tests ; aucune dépendance nouvelle) ; `reserved_subdomain_refused`, `audio_span_sequence_at_30000_1001`, `command_ref_survives_reload`, `script_checkpoint_mismatch_reported`, `gesture_command_is_one_step`, `tile_diff_entry_all_or_none`, `author_set_by_gate`, `selective_undo_blocked_until_patent_reading` (l'annulation sélective par clés et l'argument `author` ne sont pas écrits en P1 : la commande les refuse par `history.selective_undo_blocked`, raison T-NON-55, blocage levé en P8 après lecture des brevets ; l'annulation linéaire reste), `background_job_never_takes_frame_time` (sur une doublure de la bande de fond : un exécuteur de test qui note dans quelle bande chaque travail est remis ; le vrai test est `background_job_on_real_band`, à `commandes-L8`), `refused_by_host_reaches_envelope`, `memory_storage_matches_native`, `persist_promise_holds_on_every_backend`, `storage_never_blocks_a_frame_thread`, `no_wait_when_caller_may_not_wait` ; troisième passe, aussi : domaines réservés `ui`, `effects`, `input`, `water`, `traffic`, `editor` ; la table `CEDED_SUBDOMAINS` (le domaine `world` au socle, ses cinq sous-domaines cédés au module `world`) ; les verbes `load` et `unload` dans la liste fermée ; la durée d'un bloc de son en `RationalTime` | `crates/t3dd_command/**` | les six autres designs validés ; `core-L0`, `L1`, `L3`, `L4` ; `ecs-L1` ; `core-L1` (`ExtensionTrust`, troisième passe) ; **aucune dépendance sur l'ordonnanceur** | tests du registre ; C-2 frontière ; `call_never_panics`, `replay_twice_same_results_and_ids`, `outbound_full_keeps_envelopes`, `tracks_boundaries_share_nothing`, `settings_applied_next_boundary` ; DEC-136 : `play_stamp_set_by_gate`, `two_sources_one_player_keep_all_actions`, `play_order_allocates_nothing`, `play_source_places_freed_at_end`, `remote_origin_only_inputs`, `pair_queue_refuses_non_input`, `pair_queue_full_applies_nowhere`, `pair_slot_returned_on_failure`, `play_log_absent_without_rollback`, `pair_queue_absent_without_option`, `timecode_format_mismatch_refused` (seconde passe), et les autres de `commandes.md` §14 ; avec et sans chaque option | tests de la crate |
| `commandes-L2` | `t3dd_command_macros` ; attribut `play = input` et ses contraintes (DEC-136) ; seconde passe : `resumable`, `untrusted` et `trusted` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `reload_rereg_commands_same_names` | `crates/t3dd_command_macros/**` | `commandes-L1` (interface publiée) ; `core-L0b` (`syn`) | compilation réussie et refusée ; `names_follow_grammar` ; `play_input_refuses_path_argument` | tests de la crate |
| `commandes-L3` | `t3dd_link`, ses réglages `link.*` ; seconde passe : `uds_windows` ; **passe de cohérence** : la **forme B** (`mio` et `nix`, un thread, réveil par `mio::Waker`), retenue par la règle commune sur les mesures, sous réserve des remesures au calme (questions 7 à 10 de `commandes.md`) ; le réglage `link.local_transport` (socket de domaine Unix, TCP en repli, DEC-189) | `crates/t3dd_link/**` | `commandes-L1`, `L2` ; `core-L6` ; `reglages-L1`, `L2` ; `ordonnanceur-L2` ; `prep-commandes-*` | `no_link_thread_when_off`, `link_threads_match_form`, `link_rejects_*`, `malformed_wire_never_panics`, `retry_with_same_key_does_not_reapply` | tests de la crate |
| `commandes-L4` | `t3dd_mcp` ; **seconde passe** : `rmcp = "=3.11.0"`, `McpHost`, serveur minimal en plan B, `traceparent`, accord pour un outil nouveau, suite officielle de conformité ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `mcp_default_is_read_only` ; **passe de cohérence** : pages de `tools/list` pré-sérialisées, retenues par `prep-commandes-mcp-liste`, test `mcp_list_pages_prebuilt` | `crates/t3dd_mcp/**` | `commandes-L1`, `L2` ; `prep-commandes-mcp-liste` | `parity_mcp_schemas`, `mcp_search_mode_under_8k`, entrée-sortie standard | tests de la crate |
| `commandes-L5` | `t3dd_utcp` | `crates/t3dd_utcp/**` | `commandes-L1`, `L2` | `utcp_manual_conforms`, `parity_utcp` | tests de la crate |
| `commandes-L6` | `t3dd_cli`, réglages de l'outil, branchement des `project.*`, manuel ; seconde passe : complétions, OpenAPI, `t3dd merge-driver` ; `project.validate` (refuse une table `merge_conflict` et les marques `<<<<<<<`) | `crates/t3dd_cli/**` sauf `tests/dev_federation.rs` ; `docs/manual/commands.md` | `commandes-L3`, `L4`, `L5` ; `core-L8` ; `reglages-L1`, `L2` ; `scene-L10`, `reglages-L3` (seconde passe) | C-8 sur trois compositions ; `parity_terminal_to_catalog`, `http_rejects_*` ; `project_validate_refuses_merge_conflict`, `project_validate_refuses_text_marks` | tests de la crate |
| `commandes-L7` | parité de l'outillage fédéré | `crates/t3dd_cli/tests/dev_federation.rs` | `commandes-L6` ; `core-LT3` | `dev.*` dans les trois surfaces | ce fichier |
| `commandes-L8` | bout en bout sur l'exemple ; seconde passe : entiers de 64 bits et `untrusted` de bout en bout ; **troisième passe** : `background_job_on_real_band`, le vrai test de la bande de fond, sur la vraie bande ; aucune dépendance nouvelle (il attend déjà `commandes-L1`, et `ordonnanceur-L2` par `commandes-L3`) | `examples/p1-simulation/tests/commands_end_to_end.rs`, `tests/shipped_outputs.rs`, `scripts/commandes-demo.jsonl` (créés vides par `core-L7`) | `commandes-L1` à `L6` ; `core-L6`, `L7`, `L8` | `p1-simulation` piloté par `t3dd`, MCP, UTCP ; rejeu ; `check_presence` ; quatre tests des sorties ; `background_job_on_real_band` | ces fichiers |
| `commandes-L9` | banc `bench/commandes-latence` ; seconde passe : avec `prep-commandes-recherche` mesuré | `bench/commandes-latence/**` | `commandes-L6`, `L8` ; seconde passe : verdict de `prep-commandes-recherche` sur le vrai `command.search` (sa partie avant la porte est faite) | budgets de §6 publiés | banc, agent de mesures |

### 1.3 `ordonnanceur.md` (§14)

Aucun lot n'écrit le `Cargo.toml` racine.

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `ordonnanceur-L0` | manifestes des deux crates, toutes les dépendances de tous les lots ; seconde passe : `rustix` (Linux) | `crates/t3dd_topology/Cargo.toml`, `crates/t3dd_tasks/Cargo.toml` | `ordonnanceur.md` validé ; `core-L0`, `core-L0b` ; `core-L4`, `core-L5` | `tools/check.sh`, `cargo deny` | contrôles |
| `ordonnanceur-L1` | topologie, classes de threads ; **seconde passe (§3.23)** : domaines de cache et nœuds mémoire, chaîne de capacité, faits absents gardés (`absent_facts_are_recorded`), `RealtimeAudio` et son refus (`realtime_audio_class_refused_with_reason`), Android sans affinité, 30 topologies ; **mesures de `prep-ordonnanceur`** (commit mesuré `51bdf39`, versé en `6312072`, machine de mesure seulement) : la boucle témoin et son rapport à la meilleure durée vue, le facteur dérivé de `cpu.levels`, le second indice par la classe du thread principal, la résolution de l'horloge ; la longueur dérivée de `clock.resolution_ns`, l'arrêt de la boucle au seuil ; `throttle_probe_detects_injected_slowdown`, `throttled_from_start_seen_by_main_thread_class`, `probe_length_follows_clock_resolution`, `probe_loop_stops_at_threshold` | `crates/t3dd_topology/src/**`, `tests/**` ; contre-relecture (2026-11-19) : la coupure en deux groupes et le rapport des médianes (méthode saturée, boucle de la sonde), le fait `cpu.level_ratio` absent faute de séparation au-delà du bruit, la sonde bloquée sans lui (raison `level_ratio_unmeasured`, aucun repli chiffré), un rapport posé par le projet qui la débloque | `ordonnanceur-L0` ; `core-L1` ; `prep-ordonnanceur` A, E | règle sur la table de §3.3 et au hasard ; « classe relue » ; `plan_workers_assigns_domains`, `domains_read_from_sample_sysfs`, `capacity_fallback_chain_on_sample_sysfs`, `absent_facts_are_recorded`, `realtime_audio_class_refused_with_reason` ; troisième passe : `audio_core_kept_free_of_frame_workers` | tests de la crate, `level_ratio_measured_with_probe_loop`, `probe_blocked_when_level_ratio_unmeasured` |
| `ordonnanceur-L2` | noyau d'exécution ; `lib.rs`, fichiers vides de L3 à L5 ; **seconde passe** : vol « domaine d'abord », `PerfHintSink`, fin de nœud, `DedicatedRole::Peripheral`, `AttachedThread::set_timer_slack` ; **troisième passe** : `ThreadProvider` (`NativeThreads`, `NoThreads`), zéro fil de travail, appelant qui ne peut pas attendre, bande de fond `Deferred` pour `JobPriority::Background` ; `zero_worker_threads_run_everything_on_caller`, `caller_that_may_not_block_never_waits` | `crates/t3dd_tasks/src/lib.rs`, `queue/**`, `participant/**`, `sleep.rs`, `threads.rs`, `fixed.rs`, `local.rs`, `counters.rs`, `tests/l2_*.rs` | `ordonnanceur-L1` ; `core-L3`, `L4`, `L5` ; `prep-ordonnanceur` B, C | 8 voleurs ; aucun réveil perdu ; 0 allocation ; `domain_first_steals_local_then_remote`, `perf_hint_*` (deux), `peripheral_thread_declared_and_listed` | `tests/l2_*.rs` ; **mesures de `prep-ordonnanceur`** (commit mesuré `51bdf39`, versé en `6312072`) : la sonde sur un worker de frame qui va dormir, porte « en vol », fait absent quand la sonde est trop vieille, hystérésis, extinction, valeur atomique portée au registre par la façade ; `throttle_probe_never_runs_in_flight`, `stale_probe_makes_fact_absent`, `main_thread_class_reread_at_probe_rhythm`, `throttle_probe_off_costs_nothing`, `throttle_hysteresis_needs_consecutive_probes` | ; mesure saturée du rapport entre niveaux sur les workers, après l'étalonnage de la rotation et jamais avec lui, remesurée seulement quand rien n'est en vol, coupée par un lot posé et retentée à l'intervalle suivant ; `level_calibration_after_spin_calibration_never_together`, `level_remeasure_waits_for_nothing_in_flight` 
| `ordonnanceur-L3` | graphe, liaison, `ModulePresence`, nœuds exclusifs, `BlockOutput` ; test `burst_rearms_and_never_overlaps` (DEC-136) ; seconde passe : `gpu_variant` et `determinism` (DEC-173) | `src/graph/**`, `src/wait.rs`, `src/output.rs`, `tests/l3_*.rs` | `ordonnanceur-L2` | tests du graphe ; `absent_node_plans_nothing`, `refused_bind_keeps_absent_nodes_idle` ; E0597, E0382 ; `gpu_variant_declared_never_chosen_in_p1`, `gpu_variant_refused_on_deterministic_node` ; troisième passe (DEC-204) : panique attrapée par lot de système, `panicking_system_is_suspended_others_run`, `panic_in_template_node_stops_in_order` | `tests/l3_*.rs` |
| `ordonnanceur-L4` | voies, minuteurs, `JobRunner` ; seconde passe : tolérance et regroupement des minuteurs, marge de minuterie sous Linux, fond qui cède à l'énergie | `src/lane.rs`, `src/timer.rs`, `src/job.rs`, `tests/l4_*.rs` | `ordonnanceur-L2` ; `commandes-L1` | voies, minuteurs, travaux annulés ; `timers_coalesce_within_tolerance`, `background_yields_when_hot` ; troisième passe : `blocking_write_never_runs_on_a_frame_worker` | `tests/l4_*.rs` |
| `ordonnanceur-L5` | `task.*`, diagnostics, `allocation-probe` ; seconde passe : champs nouveaux de `task.*` et réglages de §9 ; tests `absent_facts_are_reported` et `realtime_audio_refusal_is_visible`, qui demandent les threads attachés de L2 et les commandes de L5 ; **troisième passe** : `task.editor.class_while_playing`, `editor_lowers_its_class_while_child_plays` (étude de l'éditeur) ; **mesures de `prep-ordonnanceur`** (commit mesuré `51bdf39`, versé en `6312072`, machine de mesure seulement) : rapport de la sonde et âge de la dernière sonde dans `task.topology.get`, sujets `task.throttled` et `task.unthrottled`, réglages `task.throttle.*` (combinaison invalide refusée) et `task.service_class` (`economy` par défaut ; la classe par image reste une candidate, pas écrite ici) ; `topology_get_reports_probe_age`, `release_not_below_slowdown_refused`, `no_main_thread_service_point_reported` | `src/commands.rs`, `src/diagnostics.rs`, `src/probe.rs`, `tests/l5_*.rs` | `ordonnanceur-L3`, `L4` ; `commandes-L1`, `L2` ; `reglages-L1`, `L2` | parité ; la sonde nomme une allocation ; troisième passe : `task.system.resume`, `task.panic.on_system`, `suspended_system_listed_and_resumed` | `tests/l5_*.rs` |
| `ordonnanceur-L6` | banc `bench/ordonnanceur`, partie « canaux » comprise (DEC-136) ; seconde passe : parties « queue », « domaines » (conçue), « repos », profils à 2, 4 et beaucoup de cœurs ; **mesures de `prep-ordonnanceur`** (commit mesuré `51bdf39`, versé en `6312072`, machine de mesure seulement) : partie « étalonnage » : un réveil après un court sommeil (B4) | `bench/ordonnanceur/**` | `ordonnanceur-L5` ; réponses de `prep-ordonnanceur` D (la barre de D) | budgets de §5 ; barre de D ; partie « canaux » | banc, agent de mesures |

### 1.4 `ecs.md` (§14)

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `ecs-L1` | réflexion ; **seconde passe** : genres `relation`, `asset_ref`, `rate`, `timecode`, `timecode_format` ; `color_space` ; unités photométriques et du son ; `display` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : genres `cell_key`, `text_key` | `crates/t3dd_reflect/**` | `ecs.md` validé ; `core-L0` (`serde`), `L1`, `L2`, `L4` | tests de §12 ; aller-retour JSON ; `handwritten_desc_passes_reader_tests` | tests de la crate |
| `ecs-L2` | `#[derive(Reflect)]` ; seconde passe : attributs `color_space`, `display` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `editor_attributes_in_descriptor`, `exported_catalog_round_trips`, `exported_catalog_ignores_keys` | `crates/t3dd_reflect_macros/**` | `ecs-L1` ; `core-L0b` | compilation réussie et refusée ; `derived_desc_equals_handwritten` ; `timecode_field_without_format_refused` (seconde passe) | tests de la crate |
| `ecs-L3` | monde, entités, stockage, identités, empreintes (par composant aussi, DEC-136) ; drapeau `predicted`, commutateur `Predicted`, marques imposées seulement sous leur option ; manifeste avec **toutes** les dépendances de la crate et les options `rollback`, `replication` ; coquilles de L4 à L8 et de L10 ; **seconde passe** : `AssetId` réexporté, `AssetRef`, `AssetHandle`, magasin de paires, stockage par groupes, `AppliedFrom` ; réexport de `t3dd_base::AssetId` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : ce lot porte les options `cell-key-128` et `full-photo` ; `cell_key_no_implicit_conversion`, `cell_key_text_roundtrip`, `cell_key_orders_same_any_machine`, `generated_id_same_any_machine`, `preview_worlds_share_nothing` ; réserves sous le budget mémoire, `trim` sans rendu au système, `trim_keeps_reserve_when_memory_never_shrinks` | `crates/t3dd_ecs/Cargo.toml`, `src/lib.rs`, `entity/**`, `registry/**`, `storage/**`, `identity/**`, `fingerprint/**`, `tests/l3_*.rs` | `ecs-L1` ; `core-L3` ; `core-L5` (`t3dd_journal` au manifeste) ; `core-L0b` (`atomic_refcell`) ; réponses de `prep-monde-cle` (troisième passe) | tests de §12 de L3 ; essai du §10 ; manifeste complet ; `relation_inverse_index_exact`, `relation_does_not_fragment_archetypes`, `groups_cost_nothing_when_unused` ; troisième passe : la crate se construit avec chacune des options `cell-key-128` et `full-photo`, seule | `tests/l3_*.rs` |
| `ecs-L4` | changements, requêtes ; `require_log_window` (point d'accroche générique, DEC-136) ; seconde passe : version lue avant écriture, `Query::groups` et `group`, observateurs ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `changed_rows_reads_nothing_when_unchanged` | `src/change/**`, `src/query/**`, `tests/l4_*.rs` ; contre-relecture : `World::abandon_step` (sortir d'un pas sans bilan, après une faute) ; test `abandoned_step_leaves_step_state` | `ecs-L3` ; `ordonnanceur-L3` | rebasage, requêtes, `written_in_*`, deux refus de liaison ; `group_iteration_matches_filter`, `observer_changes_nothing` | `tests/l4_*.rs` |
| `ecs-L5` | différé, `CreationBatch` et son origine (`BatchOrigin`, une entrée de journal par application ; un lot `World` coupé par `ecs.apply.world_batch_rows_per_step` et `ecs.apply.world_batch_bytes_per_step` (la plus petite), sa durée surveillée, l'entrée de journal sous l'option `rollback`, un lot `Service` au budget d'horloge ; DEC-136), ressources, événements, `drain_sent_commands` ; DEC-136, sans code d'option : `WorldSeed`, `PlayersResource`, `Random`, refus de la structure hors de l'autorité, puits des lignes retirées, retenue d'un index et contrôle des enregistrements au nœud de plan (`RecordCheck`, lu une fois par application) : points d'accroche génériques ; **seconde passe** : liens, nettoyage, opérations en masse, regroupement, `World::extract`, origine des lots pour l'observateur ; passe sans l'option `rollback` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `cell_batch_origin_reaches_observer`, `cell_batch_cut_by_counts_same_any_machine`, `ordered_relation_keeps_sibling_order` ; invariance à zéro worker, `same_world_zero_workers` | `src/deferred/**`, `src/resource/**`, `src/event/**`, `tests/l5_*.rs` ; `trim_nodes` (nœuds parallèles par magasin du vidage S5) | `ecs-L4` ; `ordonnanceur-L3` ; `reglages-L1` ; `commandes-L1` ; `ordonnanceur-L2` (« zéro fil », troisième passe : elle reste, pour `same_world_zero_workers`) | `same_world_any_machine` ; modèle naïf ; trois `*_allocates_nothing` ; `log_overflow_keeps_step_readers_exact` ; `remote_world_refuses_foreign_structure`, `plan_node_without_check_costs_the_same`, `world_batch_cut_by_rows` ; `relation_cleanup_same_any_machine`, `relation_cascade_destroys_once`, `bulk_*`, `regroup_same_any_machine`, `extract_*`, `batch_origin_reaches_observer` | `tests/l5_*.rs` |
| `ecs-L6` | systèmes, accès, nœuds, macros de l'ECS ; attributs `predicted`, `SystemSetup::resim`, `SystemSetup::authority`, attributs `touches`, `destroys_with` et `derived` (DEC-136) ; seconde passe : emprunt par nœud (option `borrow-per-task`), attributs `relation`, `group_key`, `cosmetic`, refus des maths de la plateforme ; attribut `family`, champ `SystemDecl::family`, méthode `SystemNeed::gate` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `reload_same_layout_loses_no_entity` ; type d'interface prédit refusé à la compilation | `src/stage/**`, `crates/t3dd_ecs_macros/**`, `tests/l6_*.rs` | `ecs-L5`, `L2` ; `ordonnanceur-L3` | accès contrôlés ; cinq tests de liaison ; `remote_world_runs_no_authority_only_system` ; `node_borrow_released_at_finish`, `cosmetic_never_reaches_predicted` ; `family_gate_plans_zero`, `family_on_exclusive_refused`, `family_rows_same_any_chunk_size`, `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order`, compilation refusée pour un nom de famille hors grammaire (`NameKey` vérifié par la dérivation, message qui cite `base.name_key_invalid`) | `tests/l6_*.rs` |
| `ecs-L7` | placement, hiérarchie, propagation ; `Placement`, `ParentLink` et `GlobalPlacement` déclarés `predicted`, la propagation `#[system(predicted, derived)]`, sans filtre d'entités (DEC-136) ; seconde passe : `spatial.parent` en lecture | `src/spatial/**`, `tests/l7_*.rs` | `ecs-L6` ; `core-L2` | propagation au bit près ; 2⁴² ; `propagation_allocates_nothing` | `tests/l7_*.rs` |
| `ecs-L8` | commandes, `WorldRead`/`WorldAccess` implémentés, réglages (dont `ecs.authority.check`), démonstration avec la commande de jeu `demo.move`, des types et systèmes de jeu `predicted` et des écrivains structurels qui disent ce qu'ils touchent, pour que l'exemple se rembobine (DEC-136) ; seconde passe : `entity.relation.*`, `entity.move`, formes par filtre, réglages `ecs.relation.on_target_destroyed` et `ecs.borrow.per_task`, marques `untrusted` | `src/commands/**`, `src/settings/**`, `tests/l8_*.rs`, `examples/p1-simulation/src/world_demo/**` | `ecs-L7` ; `commandes-L1`, `L2` ; `reglages-L4` ; `core-L7` | C-8, C-9, C-2 sur `p1-simulation` | `tests/l8_*.rs` |
| `ecs-L9` | six bancs (dont, DEC-136, `bench/ecs-structure` sur des lots du jeu de lignes de 16 octets à plusieurs centaines) ; seconde passe : extraction de 10⁵ entités ; témoin du bit sale ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : arbre d'interface de 10 000 éléments (publié) | `bench/ecs-scaling/**`, `ecs-structure/**`, `ecs-changement/**`, `ecs-hierarchie/**`, `reflect/**`, `macros-expansion/**` | `ecs-L8` | **C-4 mesuré** ; seuils de §12 | bancs, agent de mesures |
| `ecs-L10` | **DEC-136** : tout le code de l'option `rollback` de la crate (ombre, nœuds de photo, contrôle des enregistrements branché sur celui de L5, segments, plancher, cimetière et index gelés, `rollback_to`), `world.rollback.status`, `ecs.rollback.*` ; **seconde passe** : photo par bloc ou par ligne, photo complète, `world.rollback.photo.*`, observateur d'origine, retour des liens, `ecs.rollback.block_copy_margin` ; curseur prédit d'une famille ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `cell_batch_does_not_raise_floor`, `cell_batch_rewound_and_replayed`, `rollback_refused_when_cell_unavailable`, `presentation_event_same_key_after_resim`, `full_photo_without_rollback_option` (la photo complète se compare à `frame.reload.snapshot_max_permille` ; aucun réglage `ecs.reload.*`) ; porte ce qu'attend `dated_cell_entry_replays_under_rewind` (`frame-L9`) | `src/rollback/**` (coquille de L3), `tests/l10_*.rs` | `ecs-L8` ; `commandes-L2` ; `reglages-L4` | `snapshot_restore_roundtrip`, `rollback_costs_nothing_when_off`, `rollback_allocates_nothing`, `destroyed_predicted_index_frozen_until_floor`, `players_rollback_allocates_nothing`, `random_same_after_rollback`, `resim_on_unmarked_world_is_identity`, `rollback_all_scope_exact`, `predicted_toggle_in_window`, `rollback_never_crosses_a_service_batch`, `world_batch_rewound_and_replayed` ; tests avec et sans l'option ; `photo_forms_agree`, `full_photo_*`, `relation_rollback_exact` ; `family_cursor_rolls_back_with_world` | `tests/l10_*.rs` |
| `ecs-L11` | **DEC-136** : banc `bench/ecs-instantane`, dans les deux portées (`all`, `marked`) ; seconde passe : formes ligne, bloc, hybride, complète ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : photo complète à 10³, 10⁵, 10⁶ entités (publiée, comparée à `frame.reload.snapshot_max_permille` ; aucun réglage `ecs.reload.*`) | `bench/ecs-instantane/**` | `ecs-L10` | cibles de `ecs.md` §3.17 publiées | banc, agent de mesures |

`ecs-L3` et `core-L5`, vérifié : le manifeste de `t3dd_ecs` nomme `t3dd_journal`, crate neuve
née à `core-L5` ; la dépendance est donc nécessaire et suffisante (`t3dd_tasks`,
`t3dd_command`, `t3dd_settings`, `t3dd_ecs_macros` sont des crates du squelette ;
`t3dd_collections` arrive par `ecs-L1`, qui attend `core-L4`). Elle ne retarde rien :
`ecs-L1` et `core-L5` sont dans la même vague (V5), `ecs-L3` part en V6 comme avant. Elle a
disparu de `ordonnanceur-L0` (`atomic_refcell` vient de `core-L0b`). La même règle vaut
désormais pour `frame-L0` (`core-L5`) et `ordonnanceur-L0` (`core-L4`, `core-L5`), et pour le
manifeste de l'exemple (`core-L7` attend `commandes-L3`, qui crée `t3dd_link`), et, depuis
`154fa75`, pour `reglages-L1` et `scene-L0` (`core-L5`, `t3dd_journal`) : `core-L5` est en V5,
leurs vagues ne bougent pas. `t3dd_module` n'est plus au manifeste de `t3dd_scene` à `scene-L0` :
`scene-L7`, qui attend `core-L6`, en ajoute la ligne ; de même `t3dd_settings_macros` pour
`reglages-L2`.

### 1.5 `frame.md` (§14)

Tests de chaque lot : `crates/t3dd_frame/tests/l<n>_*.rs`.

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `frame-L0` | modules déclarés, fichiers vides (dont ceux de L9), manifeste complet, options `paired-tracks` et `rollback` (DEC-136) ; seconde passe : `rustix` au manifeste sous Linux et Android (`workspace = true`), coquilles `src/pacing/`, `src/clock_source/` (à `frame-L2`), `src/family/` (à `frame-L3`) | `crates/t3dd_frame/Cargo.toml`, `src/lib.rs` | `frame.md` validé ; `core-L0b` (seconde passe : `rustix`) ; `core-L1`, `L3`, `L4` ; `core-L5` | `tools/check.sh` | — |
| `frame-L1` | temps et pistes ; `TrackRole` dans `TrackSpec`, `TrackGroup` (DEC-136) ; **seconde passe** : `Rate` dans `TrackSpec` et l'ancre, modes `lockstep` et `external` | `src/clock/**`, `src/track/**`, `tests/l1_*.rs` | `frame-L0` ; `reglages-L1` | `catchup_follows_rate`, `segment_index_never_grows`, `time_scale_does_not_change_results`, `tracks_grow_without_restart`… ; `rational_rate_never_drifts` | `tests/l1_*.rs` |
| `frame-L2` | conducteur, anneau ; crochet de piste `TrackHook` (`LotChoice::Run` ou `NotYet`, redemandé à la fin de chaque lot de pas de l'autre piste ; `validate_graph` à chaque compilation), plus de deux graphes par piste (DEC-136, sans code d'option) ; **seconde passe (§3.16)** : cycle `lockstep`, source d'horloge extérieure et son repli, plusieurs étages de sortie, `PresentationClock`, `PacingMarkers`, précision de l'attente, `HelperSleepWaiter`, `FutexDeadlineWaiter`, `FrameLoad` ; **troisième passe** : mode conduit par l'hôte (`ConductorDrive::Host`, `run_one_image`), `host_driven_image_never_waits` ; **mesures de `prep-ordonnanceur`** (commit mesuré `51bdf39`, versé en `6312072`, machine de mesure seulement) : test `conductor_never_runs_the_probe` : la sonde ne tourne jamais chez le conducteur, son cycle reste sous 2 µs | `src/conductor/**`, `src/ring/**`, `src/pacing/**`, `src/clock_source/**` (coquilles de `frame-L0`), `tests/l2_*.rs` ; contre-relecture : l'emplacement du crochet de fin d'exécution `RunEndHook` (un par genre de lot, vide par défaut), appelé par le port sur le worker avant le dépôt ; tests `run_end_hook_called_on_worker_before_deposit` et `run_end_hook_empty_costs_nothing` ; aucune dépendance ajoutée | `frame-L1` ; `ordonnanceur-L3` ; `commandes-L1` (seconde passe : `TimeBase`) ; réponses de `prep-image-par-image` | `tracks_run_concurrently`, `output_stall_bounded`, `refused_run_is_retried`, C-2 ; `hooks_cost_nothing_when_empty`, `track_hook_not_yet_is_reasked` ; `external_clock_drives_steps`, `clock_source_loss_falls_back_visibly`, `two_output_stages_keep_their_rates`, `waiter_precision_is_reported`, `helper_sleep_waiter_wakes_early_and_on_time`, `frame_load_reports_gpu_when_given` (`timecode_source_is_a_time_base` va à `frame-L6`) | `tests/l2_*.rs` |
| `frame-L3` | gabarit du pas, nœuds 1, 2, 9, 10, lot de service, budget lu à k+1 ; DEC-136, sans code d'option : étape (a′), phase `send` vide, variantes du gabarit (`StepVariant`), crochets `BoundaryHook` et `SettingsFanout`, bornes `command.play.*` de la piste (`play_limits`), joueur 0 à la naissance d'un monde ; seconde passe : familles de systèmes à cadence et à budget, sous-pas (`FamilyCadence::SubSteps`), quota calculé ; **troisième passe** : crochet `ServiceHook::CodeSwap` et son plafond ; `code_swap_hook_runs_between_steps` (double de `CodeSwap`, sans `t3dd_module`) | `src/step/**`, `src/service/**`, `src/family/**` (coquille de `frame-L0`), `tests/l3_*.rs` ; contre-relecture : pause décidée avant l'étape (f) du nœud 1 ; crochet de fin d'exécution du lot de pas (`World::abandon_step` sur `Failed`) ; tests `paused_run_never_opens_step` et `failed_step_closed_before_world_returns` ; pas de dépendance à ajouter (`ecs-L6` attend déjà `ecs-L5`, qui attend `ecs-L4`) | `frame-L2` ; `ecs-L6` ; `commandes-L1` ; `reglages-L1` | `step_order_is_fixed`, `system_commands_order_is_total`, `boundary_budget_follows_settings_version`, `service_*`, `disabled_module_has_no_node`, `service_graph_installed_between_lots`, `send_phase_has_no_node_without_net`, `hooks_cost_nothing_when_empty`, `play_limits_follow_track_settings` ; `family_cadence_spreads_by_phase`, `family_substeps_run_n_times`, `family_never_slows_the_step`, `family_duplicate_refused` (le quota relevé et rejoué va à `frame-L6`) | `tests/l3_*.rs` |
| `frame-L4` | publication, interpolation, cadence ; seconde passe : `follow_sim`, `sample_at`, `sample_many` ; **troisième passe** : étape « interface » (`InterfaceStage`), horloge des effets (`EffectClock`), redessin à la demande et cadence de fond par étage ; `ui_stage_absent_without_module`, `ui_stage_never_waits_over_budget`, `effect_clock_has_no_drift`, `effect_clock_lockstep_is_a_function_of_image_number`, `on_demand_output_draws_nothing_at_rest`, `background_rate_applies_per_output` ; mesures de `prep-frame-attente` : `frame.publish.threads` et la tâche de fond qui mesure `memory.copy_saturation_threads`, `publish_threads_default_read_at_start` | `src/publish/**`, `src/interp/**`, `src/cadence/**`, `tests/l4_*.rs` | `frame-L0` ; `ecs-L7` ; `core-L2` ; `reglages-L1` ; `frame-L2` (seconde passe : types de `src/pacing/`) | `interpolation_*`, `publish_copies_only_moved`, `display_sets_follow_toggles` ; `interpolation_follow_sim_when_allowed`, `sample_at_instant_is_exact_between_steps`, `shutter_instants_use_kept_steps` ; `publish_reads_world_once_for_n_views` | `tests/l4_*.rs` |
| `frame-L5` | sommeil, réveil | `src/idle/**`, `tests/l5_*.rs` | `frame-L3` ; `ecs-L4` ; `core-L5` | cinq tests de sommeil et de réveil | `tests/l5_*.rs` |
| `frame-L6` | commandes, réglages, historique, manuel ; le rôle et le groupe de chaque piste dans `frame.status`, pause à un pas commun, pas à pas et reprise de tout le groupe (DEC-136) ; seconde passe : réglages et commandes nouveaux (`frame.clock_source.list`, cadences rationnelles…) ; **troisième passe** : réglages `frame.ui.*`, `frame.effects.*`, `frame.reload.max_pause_steps`, `frame.reload.snapshot_max_permille`, `frame.output.redraw`, `frame.output.background_rate_hz` (`Option<Rate>`) ; `aim_intent_dated_to_the_shown_step` | `src/commands/**`, `src/settings.rs`, `src/history/**`, `tests/l6_*.rs`, `docs/manual/frame.md` | `frame-L2` à `L5` ; `commandes-L1`, `L2` ; `reglages-L1`, `L2` | `frame_commands_reachable`, `frame_settings_declared`, `pause_and_run_record_alike`, `group_pause_stops_at_common_step` ; seconde passe : `timecode_source_is_a_time_base` (venu de L2), `family_quota_is_recorded_and_replayed` (venu de L3) | `tests/l6_*.rs` |
| `frame-L7` | piste principale, sortie d'essai, rejeu, C-2 des transitions ; seconde passe : script image par image, mode « repos puis reprise » | `examples/p1-simulation/src/output_stage.rs` (coquille de `core-L7`) ; fichiers neufs : `scripts/frame-replay.jsonl`, `tests/replay.rs`, `tests/frame_transitions.rs` | `frame-L6` ; `core-L7` | `replay_is_exact_across_rates` ; `frame_transitions_allocate_nothing` ; `lockstep_output_is_a_function_of_image_number` (`debug_tools_change_nothing` va à `frame-L9`, qui écrit `frame.pairing.compare`) | `tests/replay.rs`, `tests/frame_transitions.rs` |
| `frame-L8` | bancs ; seconde passe : B6, B7, B8, cas à 480 Hz, profils de cœurs | `bench/scene-immobile-cpu/**`, `bench/frame-pipeline/**` | `frame-L7` | **C-5 CPU mesuré** ; seuils de §6 | bancs, agent de mesures |
| `frame-L9` | **DEC-136** : tout le code des options `paired-tracks` et `rollback` de la crate, branché sur les points d'accroche de L1 à L3 et L6 : un miroir par autorité, naissance du miroir, copie des actions (`PairQueue`, estampille entière), joueurs et réglages au même pas, reprise de la paire si les mondes sont égaux, marche liée, `frame.resim.enable`/`disable` et la règle de la portée `all` (vérifiée à chaque compilation), `frame.rewind.from_start`, la page `docs/manual/rewind.md`, le `PlayLog` de `commandes-L1` tenu pour chaque piste `predicting`, rafales et étalement, graphe de resimulation, rembobinage, clés d'effet et `EffectLedger` bornés ; `EffectOutbox` ; commandes et réglages des options ; un fichier de test neuf de l'exemple ; seconde passe : `frame.effects.cancel_fade_ms` ; **troisième passe** : `dated_cell_entry_replays_under_rewind` (origine `BatchOrigin::Cell` d'`ecs-L10`) | `src/pairing/**`, `src/resim/**`, `src/effects/**` (coquilles de L0), `tests/l9_*.rs` ; `examples/p1-simulation/tests/pairing.rs` (neuf), `docs/manual/rewind.md` (neuf) | `frame-L6` ; `ecs-L10` ; `commandes-L1`, `L2` ; `reglages-L1`, `L4` ; `core-L7` | dans la crate : `pair_player_changes_apply_same_step`, `pair_resumes_only_when_worlds_match`, `pair_pause_step_resume_stays_matched`, `pair_lockstep_never_deadlocks`, `pair_follows_mirror_clock`, `rewind_all_scope_restores_births_and_deaths`, `resim_reads_world_position_like_first_pass`, `rewind_keeps_world_position_coherent`, `rewind_publishes_a_teleport`, `rewind_before_load_refused`, `world_batch_same_cuts_solo_pair_burst`, `resim_rejects_unpredicted_structural_writer`, `resim_rejects_predicted_writer_of_local_type`, `resim_spawn_by_predicted_system_not_duplicated`, `resim_check_reruns_on_recompile`, `resim_enable_refused_without_predicted_types`, `pair_queue_holds_a_catchup_lot`, `resim_enable_changes_nothing`, `resim_enable_refused_in_group`, `resim_on_unmarked_track_is_identity`, `resim_without_change_is_identity`, `resim_has_no_outside_effects`, `resim_spreads_over_lots`, `rollback_restore_rewinds_clock_and_log`, trois tests d'allocation, `effects_over_step_bound_dropped`, `pairing_commands_reachable`, `debug_tools_change_nothing` (seconde passe, venu de `frame-L7`, `tests/l9_debug_tools.rs`) ; dans l'exemple : `solo_matches_paired`, `local_pair_role_starts_a_pair`, `script_and_ui_same_player_in_pair`, `rewind_from_start_needs_one_command` ; tests avec et sans chaque option | `tests/l9_*.rs`, `examples/p1-simulation/tests/pairing.rs` |
| `frame-L10` | **DEC-136** : bancs `bench/resimulation`, `bench/session-solo` (« accord » entre le build solo et le build multijoueur, « porte », « pas », « binaire ») | `bench/resimulation/**`, `bench/session-solo/**` | `frame-L9` ; `frame-L7` ; `core-L7` ; `ecs-L8` ; `scene-L7` | cibles de `frame.md` §3.15 publiées ; accord tenu ; coût du solo dans le bruit ; aucun symbole témoin des options dans le build solo | bancs, agent de mesures |

### 1.6 `reglages.md` (§14)

Aucun lot n'écrit `[workspace.dependencies]` ni `tools/crates.tsv`.

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `reglages-L1` | `t3dd_settings` ; manifeste complet ; `src/file/mod.rs` et `src/commands/mod.rs` vides ; valeurs imposées, empreinte des réglages `simulation` (DEC-136 ; le drapeau `secret` renvoyé à P9b) ; seconde passe : types `Rate` et `ColorSpace`, forme facultative `Option<T>` (vide `{}` en TOML, `null` en JSON, distinct d'absent ; demandée par `frame.output.rate_hz`), portée `output`, périphériques du son synthétiques ; codes `setting.not_per_output`, `setting.unknown_output` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `user_scope_resolves_per_profile`, `user_profile_starts_from_platform_facts`, `unknown_user_address_refused` ; la table des machines synthétiques prend trois faits : `host.caller_may_wait`, `memory.returns_to_system`, `device.class` (`desktop`, `laptop`, `console`, `handheld`, `tablet`, `phone`, `browser`), et `memory.copy_saturation_threads` dans ses deux cas, présent et absent, et `cpu.throttled`, vrai et faux ; `clock.resolution_ns` dans la table des machines synthétiques, en version fine et en version grossière ; la règle des faits dérivés (`cpu.throttled` en est un) et le refus d'un cycle entre un fait dérivé et les réglages qu'il lit (`setting.fact_cycle`), test `derived_fact_cycle_refused` | `crates/t3dd_settings/**` sauf `src/file/**`, `src/commands/**`, `tests/files_*`, `tests/commands_*` | les six autres designs validés ; `core-L1`, `L4`, `L5` (`t3dd_journal` au manifeste) ; `ecs-L1` ; `core-L0b` | résolution, provenance, profils, limites ; `same_inputs_same_result` ; `resolves_on_synthetic_machines` ; `settings_task_allocates_nothing_in_steady_state` ; `output_common_entry_applies_to_every_stage`, `unknown_output_address_refused` ; `optional_setting_round_trips_empty`, `optional_setting_empty_is_not_absent` | tests de la crate |
| `reglages-L2` | `t3dd_settings_macros`, crate créée entière (`simulation` exige `scope = track`, DEC-136) ; sa seule ligne au manifeste de `t3dd_settings` et la réexportation de `lib.rs` ; seconde passe : `only_in`, refus d'un `debug.*` marqué `simulation` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `editor_settings_refuse_project_source` | `crates/t3dd_settings_macros/**` ; par exception écrite (`reglages.md` §14, ligne L1), la ligne `t3dd_settings_macros` de `crates/t3dd_settings/Cargo.toml` et la ligne de réexportation de `crates/t3dd_settings/src/lib.rs` | `reglages-L1` (interface publiée) ; `ecs-L2` ; `core-L0` ; `core-L0b` | compilation réussie et refusée ; `default_exists_once` | tests de la crate |
| `reglages-L3` | fichiers de réglages ; seconde passe : partagé ou local, `file::merge3`, ligne `#:schema`, TOML 1.0 ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : fichiers par `StorageBackend` ; `user_profile_file_round_trips`, `settings_round_trip_on_memory_storage` | `src/file/**`, `tests/files_*` | `reglages-L1` ; `ecs-L1` ; `prep-reglages-formats` ; `commandes-L1` (`StorageBackend`, troisième passe) | cinq tests de lecture, d'édition, de migration | `tests/files_*` |
| `reglages-L4` | `setting.*` (dont `setting.get_fingerprint`, DEC-136), `settings_coverage`, manuel généré ; seconde passe : `setting.file.merge`, `setting.schema.generate`, marques `untrusted` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `user_profile_follows_platform_when_asked` | `src/commands/**`, `tests/commands_*`, `docs/manual/settings.md` | `reglages-L1`, `L2` ; `commandes-L1`, `L2` | C-9 sur les déclarations présentes ; `schema_matches_validation` ; deux refus | `tests/commands_*` |
| `reglages-L5` | **pas un lot** : demande à `core-LT5` | — | — | — | — |
| `reglages-L6` | intégration sur l'exemple : réglages du projet (dont ceux de `frame-L7`), test de bout en bout, C-9 sur `p1-simulation` ; seconde passe : ligne `#:schema` sur les fichiers de l'exemple | `examples/p1-simulation/settings/**` (`project.toml` est une coquille de `core-L7`, puis à ce lot seul), `settings/platforms/*.toml`, `scripts/reglages-demo.jsonl` et `tests/settings_integration.rs`, tous trois neufs, créés par ce lot, aucun autre lot n'y écrit ; aucun fichier de `t3dd_engine`, `t3dd_module`, `t3dd_frame` | `reglages-L1` à `L4` ; `ecs-L8`, `core-L7`, `frame-L7` | C-9 sur `p1-simulation` ; cinq tests d'intégration | `tests/settings_integration.rs` |
| `reglages-L7` | banc `bench/reglages` | `bench/reglages/**` | `reglages-L6` | budgets de §6 et §12 | banc, agent de mesures |

Le branchement du registre est demandé aux lots qui possèdent les fichiers
(`reglages.md:2165-2176`) : `core-L7`, `core-L6`, `frame-L1`, `frame-L3`, `frame-L4`,
`frame-L6`. Leurs §14 le reprennent désormais dans leur contenu, et `core-L6`, `frame-L1`,
`L3`, `L4` dépendent de `reglages-L1` (`core.md:2657`, `frame.md:1898-1904`).

### 1.7 `scene.md` (§14)

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `scene-L0` | squelette : manifeste (sans `t3dd_module` ; hôtes du module, `server` compris, DEC-136), `lib.rs`, `state.rs`, `mod.rs` et `module.rs` vides ; seconde passe : option `engine` au manifeste, `lib.rs` déclare `merge` | `crates/t3dd_scene/Cargo.toml`, `src/lib.rs`, `src/state.rs` | `scene.md` validé ; `core-L1`, `L4`, `L5` (`t3dd_journal` au manifeste) ; `ecs-L1`, `ecs-L3` ; `core-L0b` | `tools/check.sh` | — |
| `scene-L1` | format et migration ; **seconde passe** : écrivain TOML 1.0, ligne `#:schema`, clés réservées, pistes, `meta`, `source_key`, chargement différé, fichiers d'or ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `cell_delta_round_trips`, `cell_delta_base_mismatch_kept`, `sound_track_event_curve_round_trips`, `effect_instance_round_trips_seed`, `thumbnail_key_round_trips`, `save_golden_files_open_current`, `save_newer_than_game_refused` | `src/format/**`, `src/migrate/**`, `tests/format.rs`, `tests/migrate.rs` | `scene-L0` ; `ecs-L1`, `L2` ; `prep-scene-formats` ; réponses de `prep-pistes` (seconde passe) | « format », « migration » ; `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output`, `golden_files_open_current`, `reserved_keys_round_trip_bytes`, `unknown_curve_kind_kept` | ces fichiers |
| `scene-L2` | document, identités, index ; seconde passe : `AssetRef`, `source_key` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` | `src/document/**`, `src/identity/**`, `src/index/**`, `tests/identity.rs` | `scene-L1` ; `ecs-L3` | « identités », « inconnues », trois aller-retour ; `asset_path_refused`, `asset_ref_round_trips`, `source_key_found` | `tests/identity.rs` |
| `scene-L3` | compositions ; seconde passe : instances différées | `src/compose/**`, `tests/compose.rs` | `scene-L2` | « compositions », `catalog_grows_past_capacity` | `tests/compose.rs` |
| `scene-L4` | projection, chargement, nœud S4 ; lots du nœud S4 d'origine `Service { owner: "scene" }`, chargement selon la liste `ModulesNotHosted` reçue (DEC-136 ; sans `t3dd_module`) ; seconde passe : projection partielle ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `cell_projection_is_pure` | `src/project/**`, `src/load/**`, `tests/project.rs` | `scene-L2`, `L3` ; `ecs-L5` ; `ordonnanceur-L4` ; `frame-L3` ; `commandes-L1` | « projection », rejeu à deux pistes, réservation par tranches, `same_identities_any_composition`, `server_skips_client_only_modules_silently`, C-2 au repos ; `meta_never_projected`, `deferred_subtree_not_projected_until_added` | `tests/project.rs` |
| `scene-L5` | éditions, annulation | `src/edit/**`, `tests/edit.rs` | `scene-L2`, `L4` ; `commandes-L1` | « annulation et clients », trois tests d'allocation et de découpage, propriété | `tests/edit.rs` |
| `scene-L6` | enregistrement ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : fichiers `src/save/**` ; lecture et écriture par `StorageBackend` ; `migration_same_from_file_and_memory`, `save_photo_is_one_step`, `save_written_atomically`, `play_snapshot_is_current_state`, `selection_never_written`, `heavy_inline_refused_at_save`, `scene_round_trip_on_memory_storage` | `src/save/**`, `tests/save.rs` | `scene-L1`, `L2`, `L4` ; `commandes-L1` | B7 ; aller-retour ; quatre `scene_*` ; `reload_*`, `save_as_*` ; seconde passe : `save_migrates_only_touched_objects` | `tests/save.rs` |
| `scene-L7` | commandes (dont `scene.get_fingerprint`, DEC-136), réglages, module (dont la liste `ModulesNotHosted` tirée de l'annuaire, DEC-136), refus de `scene.open` et des éditions vers une paire en marche (`scene.pair_running`, DEC-136), démonstration, test de fin, référence du format ; seconde passe : quatre réglages neufs, commandes de `scene-L10` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `field_state_reports_mixed`, `override_apply_requires_level`, `override_remove_requires_target` | `src/commands/**`, `src/settings/**`, `src/module.rs`, `tests/end_to_end.rs`, `docs/manual/scene-format.md`, la seule ligne `t3dd_module` de `crates/t3dd_scene/Cargo.toml` (exception écrite, `scene.md` §10, §14), `examples/p1-simulation/src/scene_demo/**`, `examples/p1-simulation/scenes/**` (coquilles de `core-L7`) | `scene-L3` à `L6` ; `reglages-L4`, `commandes-L2` ; `core-L6`, `core-L7` ; `scene-L10` (seconde passe) | C-8, C-9, `signals_have_a_channel`, `document_required_when_ambiguous`, **`save_reload_gives_same_world`** ; `pair_projection_held_until_pause`, `scene_schema_validates_golden_files` | `tests/end_to_end.rs` |
| `scene-L8` | comparaison ; seconde passe : diff sémantique (déplacé, renommé, chemins lisibles) | `src/diff/**`, `tests/diff.rs` | `scene-L2`, `L3` | tests de diff ; `diff_reports_moved_and_renamed`, `diff_text_form_is_stable` | `tests/diff.rs` |
| `scene-L9` | bancs ; seconde passe : fusion de 10⁶ objets ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : scénario « sauvegarde » (publié) | `bench/scene-document/**`, `bench/cmp-scene-files/**` | `scene-L7` | B1 à B8, B10 ; B9, B11 publiés ou reportés | bancs, agent de mesures |
| `scene-L10` | **seconde passe (DEC-143)** : fusion à trois voies champ par champ (`scene.merge`), son algorithme et ce que le pilote de fusion appelle ; compile sans l'option `engine` | `src/merge/**`, `tests/merge.rs` | `scene-L1`, `scene-L2`, `scene-L5`, `scene-L8` ; `commandes-L1`, `commandes-L2` ; réponses de `prep-scene-fusion` (partie avant la porte) | `merge3_*`, `merge_driver_falls_back_to_git_text`, `track_merged_by_target` ; verdict de `prep-scene-fusion` sur notre pilote : 0 conflit sur S1, 0 fusion fausse sur S1 à S4 | `tests/merge.rs` |


### 1.8 Bancs préparatoires ajoutés ou étendus par les seconde et troisième passes

Ce ne sont pas des lots du §1 : ce sont des bancs préparatoires (DEC-107), écrits par un agent de
mesures dans `bench/`, hors du workspace, relus, puis mesurés un à un, au calme si possible (DEC-103), **avant la
validation du design qui les demande**. Ils n'entrent pas dans le calcul des vagues ; un lot qui
attend leurs réponses le dit dans sa colonne « Dépend de » (« réponses de `prep-…` »). **Chacun
a sa fiche dans `docs/plan/P1-bancs-preparatoires/`** (le fichier du design qui le demande) : les
fiches des bancs neufs et des compléments sont écrites (`5ba746a`) ; deux bancs s'y mesurent en deux
temps, une partie avant la porte et un verdict sur notre code, après son lot.

| Banc | Neuf ou complément | Design qui le demande | Question | Fiche | Qui attend ses réponses |
|------|:---:|-----------------------|----------|-------|-------------------------|
| `prep-temps-rationnel` | neuf | `core.md` §3.13, `frame.md` §3.16 (DEC-181) | coût par pas de la cadence rationnelle face à l'entière, aucune dérive sur 24 h, aller-retour du code temporel sur 10⁶ valeurs | `core.md` (fiche neuve), lue aussi par `frame.md` | `core-L1` |
| `prep-image-par-image` | neuf | `frame.md` §3.16 (DEC-181) | `lockstep` donne-t-il la même image au bit près à chaque lancement, sans saut sur 10⁵ images, N instants dans l'obturateur | `frame.md` (fiche neuve) | `frame-L2` (le cycle `lockstep`) |
| `prep-memoire`, compléments B1 et B3 | complément | `core.md` §6.7 | mimalloc 3.3.2 contre la dernière 3.x ; gros blocs directs par `memmap2` : part rendue, coût | `core.md` (amendée) | `core-L0` (B1 : la version), `core-L3` (B3 : `DirectBuffer`) |
| `prep-maths`, complément B5 | complément | `core.md` §3.14 (T-CPU-12) | `fearless_simd` contre `wide` sur les séries | `core.md` (amendée) | `core-L2` |
| `prep-frame-attente`, partie « Windows et Linux » (B1 de l'étude de l'ordonnanceur) | complément | `frame.md` §3.16 point 7 | précision de `park_timeout`, `sleep`, minuteur haute résolution, marge de minuterie, à 120 et 480 Hz | `frame.md` (amendée) | aucun lot : **conçue, non mesurée** tant qu'aucune machine Windows ou Linux n'existe |
| `prep-frame-attente`, partie A rejouée en classe `critical` (remesure, troisième passe) | remesure | `frame.md` §3.5 (Q-W1, Q-W2) | le retard d'un quart de l'attente disparaît-il quand le conducteur est en classe `critical` ? Les seuils de l'attente (250 µs au p99) se jugent sur cette remesure | `frame.md` (fiche, « Ce qui reste à mesurer », point 1) | **avant la porte de `frame.md`** |
| `prep-frame-attente`, partie D au calme (remesure, troisième passe) | remesure | `frame.md` §3.9 (Q-W7) | débit mémoire à 10⁶ entités, machine calme : point de saturation, publication sur 8 threads, décision du double tampon de colonnes | `frame.md` (fiche, point 2) | **avant la porte de `frame.md`** |
| `prep-commandes-socket`, forme A au calme ; `prep-commandes-reveil`, p99 à 60 Hz et contrôle en `standard` au calme, et série « cœurs saturés » avec le réveillé en `standard` (remesures, troisième passe) | remesure | `commandes.md` | ce que la fiche de `commandes.md` demande de remesurer au calme | `commandes.md` (fiche) | **avant la porte de `commandes.md`** |
| `prep-ordonnanceur`, remesure au calme et **complément de banc** (troisième passe ; mesure du commit `51bdf39`, versée en `6312072`, machine de mesure seulement) | remesure et complément | `ordonnanceur.md` §3.25 | machine calme, secteur branché, aucun autre programme (la mesure a tourné sous 125 à 427 % de charge étrangère), à une résolution qui rende le bruit lisible : **A**, la classe du service en **trois séries**, `economy`, `idle` et la combinaison (le drapeau « image en cours » du conducteur, la classe changée à la prise de tâche seulement si elle doit changer), avec le **coût d'un changement de classe** publié ; **A5, la sonde elle-même**, et son **taux de fausses alertes** en six cas : sans charge, avec charge, sous `-c utility`, sous `-b`, en basse consommation, lancement déjà bridé ; **B**, le réveil (5 µs, 50 µs) ; **B4**, l'étalonnage ; **C**, C3 en **deux séries**, l'actuelle et une à producteurs et consommateurs au plus égaux aux processeurs ; **D** | `ordonnanceur.md` (fiche, « À remesurer ») | **avant la porte de `ordonnanceur.md`** |
| `prep-ordonnanceur`, E2 sur secteur (troisième passe ; machine de mesure seulement) | remesure | `ordonnanceur.md` §3.25 point 9 | le mode basse consommation, secteur branché : séparer son effet (−16,5 % relevé) de celui de la batterie | `ordonnanceur.md` (fiche) | **avant la porte de `ordonnanceur.md`** |
| `prep-ordonnanceur`, compléments C et D (B2, B3) ; **non mesurés par la mesure de `51bdf39`** : `forte`, `bevy_tasks`, la file à blocs, C4, C5 ; **écrits et fusionnés** (`1353cdc`, dans la fusion `74d5c95`), **seule leur mesure reste, avant la porte de `ordonnanceur.md`** | complément | `ordonnanceur.md` §3.23 (T-NON-11) | `forte` et `bevy_tasks` dans la barre de D ; file à blocs contre Chase–Lev sur peu de tâches et sur des millions | `ordonnanceur.md` (amendée) | complément C (B3, la file à blocs) : `ordonnanceur-L2`, qui attend déjà « réponses de `prep-ordonnanceur` B et C » (`ordonnanceur.md` §14) ; complément D (B2, `forte` et `bevy_tasks` dans la barre de D) : `ordonnanceur-L6`, qui prend la barre quand ce complément l'a mesurée ; aucun autre lot |
| `prep-ecs-contention`, `prep-ecs-masse`, `prep-ecs-photo-grain`, `prep-ecs-groupes`, `prep-ecs-xarch` (CI), `prep-ecs-simd`, `prep-ecs-relations`, `prep-ecs-positions`, `prep-ecs-classique` | neufs | `ecs.md` (DEC-151, T-ECS-1 à T-ECS-10) | ceux de `ecs.md` §12 | `ecs.md` (fiches neuves) | aucun lot : ces bancs précèdent la porte de `ecs.md` et n'apparaissent dans aucune colonne « Dépend de » ; leurs réponses entrent dans le design avant sa validation (`prep-ecs-xarch` devient en plus l'étape `xarch-identity` de `core-LT7`) |
| `prep-grande-maquette` | neuf | `ecs.md` (DEC-181, étude des usages hors jeu, B3) | 10⁶ et 10⁷ entités en projection partielle ; erreur de position relative à la caméra loin de l'origine | `ecs.md` (fiche neuve) | aucun lot : il précède la porte de `ecs.md`, sans retenir de lot |
| `prep-scene-fusion`, partie avant la porte | neuf | `scene.md` (DEC-143 ; la porte de `scene.md` est rouverte par DEC-219 : le banc se mesure avant que le mainteneur représente le design) | `git merge-file` et Mergiraf (étalon extérieur, jamais une dépendance) sur S1 à S4 : la barre à passer ; rien ne se choisit | `scene.md` (fiche neuve) | la nouvelle porte de `scene.md` (DEC-219) ; `scene-L10` (« réponses de `prep-scene-fusion` ») |
| `prep-scene-fusion`, verdict | neuf | `scene.md` (DEC-143) | notre pilote sur les mêmes données : 0 conflit sur S1, 0 fusion fausse sur S1 à S4, fichier toujours valide ; 10⁶ objets publié | `scene.md` (la même fiche) | joué après `scene-L10`, critère de fin du lot ; la fusion de 10⁶ objets avec `scene-L9` |
| `prep-pistes` | neuf | `scene.md` (DEC-181, B4) | 10⁵ courbes à 10 clés par image ; temps en entiers contre flottants | `scene.md` (fiche neuve) | la nouvelle porte de `scene.md` (DEC-219) ; `scene-L1` |
| `prep-commandes-recherche`, partie avant la porte | neuf | `commandes.md` (T-PIL-6) | 50 intentions figées, catalogue tiré des tables des sept designs, classement par une boucle de référence BM25 : BM25 et une table de synonymes peuvent-ils tenir 95 % ? | `commandes.md` (fiche neuve) | la porte de `commandes.md` |
| `prep-commandes-recherche`, verdict | neuf | `commandes.md` (T-PIL-6) | le vrai `command.search` sur le vrai registre : la bonne commande dans les trois premiers résultats ; c'est ce verdict qui compte | `commandes.md` (la même fiche) | `commandes-L9` |
| `prep-reglages-lecture` | neuf | `reglages.md` (T-REG-5) | lecture d'un réglage dans un système chaud face à la lecture atomique, au verrou et à `arc-swap` (1.9.5, dans le banc seulement) | `reglages.md` (fiche neuve) | aucun lot : il précède la porte de `reglages.md`, sans retenir de lot |
| `prep-monde-cle` (troisième passe) | neuf | `ecs.md` (T-MON-1) | clé de cellule sur 64 contre 128 bits, tableau contre table de hachage, 10⁶ cellules : recherches par seconde, mémoire, tri | `ecs.md` (fiche neuve, « `bench/prep-monde-cle/` ») | `ecs-L3` |
| `prep-panne-systeme` (troisième passe) | neuf | `ordonnanceur.md` §3.24 (DEC-204, T-JEU-8) | taille de l'exécutable, vitesse d'un graphe de systèmes et durée de la récupération, en `unwind` contre `abort`, sur une maquette en bibliothèque standard | `ordonnanceur.md` (fiche neuve, « Troisième passe ») | aucun lot : il précède la porte ; hors du bruit, le choix revient au mainteneur avec la mesure |
| `prep-durable-plateforme` | neuf, plus tard | `scene.md` (T-DOC-8 : l'écriture sans perte d'un document, par plateforme) | la durée de la synchronisation complète et du renommage de remplacement, par plateforme ; « conçu sans être mesuré » sous Linux et Windows | `scene.md` (plus tard) | — |

Les bancs qui ne se mesurent que sur une machine absente (Windows, Linux, téléphone, plusieurs
domaines de cache) sont écrits maintenant et marqués « conçus, non mesurés » (DEC-142, DEC-148).

---

## 2. Ordre de lancement

### 2.1 Ce que chaque validation ouvre

`core-L0b` attend **les sept** validations, et tout lot qui emploie une de ses clés l'attend :
`ordonnanceur-L0` (donc tout l'ordonnanceur), `ecs-L2`, `ecs-L3` (donc `ecs-L3` à `L9`),
`commandes-L2` (donc `L3` à `L9`), `reglages-L1` et `L2`, `scene-L0` (donc toute la scène),
`core-LT4`. `commandes-L1` et `reglages-L1` demandent de plus les six autres designs
validés. Ce qui peut partir avant la septième validation :

| Designs validés | Lots qui peuvent partir |
|-----------------|-------------------------|
| `core.md` seul | rien : `core-L0`, qui précède tous les lots, attend aussi `commandes.md` |
| `core.md` et `commandes.md` | `core-L0`, puis `core-L1` à `L5`, `core-L8` ; `core-LT1` si l'amendement de `workspace.md` est validé ; `core-LT2` aussi, une fois tous les bancs préparatoires fusionnés (§4.3 point 39, fermé) |
| et `ecs.md` | `ecs-L1` |
| et `frame.md` | `frame-L0` (puis rien : `frame-L1` attend `reglages-L1`) |
| les sept | `core-L0b`, puis tout le reste |

Le parallélisme de P1 n'existe donc qu'après la septième validation ; `core-L0b` reste en
une passe, sans coût, puisque `commandes-L1` et `reglages-L1` attendent déjà les sept. Ordre de validation conseillé au mainteneur : `core.md` et
`commandes.md` ensemble (pour `core-L0`), puis `ecs.md`, `frame.md`, et les trois autres.

### 2.2 Vagues, cinq agents au plus

Calcul sur la table du §1, sept designs validés, **cinq lots au
plus en même temps** ; les lots en tête de vague ont le plus long chemin derrière eux. Un
lot part dès que ses propres dépendances sont fusionnées, sans attendre la fin de la vague.

| Vague | Lots (≤ 5) | Ce qui la débloque | Remarque |
|:---:|------------|--------------------|----------|
| V1 | `core-L0` | `core.md`, `commandes.md` validés | seul : il écrit le `Cargo.toml` racine |
| V2 | `core-L1`, `core-L0b`, `core-L2`, `core-LT1` | `core-L0` ; les sept validés pour `L0b` | `core-L0b` est le seul de la vague à écrire `[workspace.dependencies]` |
| V3 | `core-L3`, `core-LT2` | `core-L1`, `core-LT1` | |
| V4 | `core-L4` | `core-L3` | goulet : un seul lot possible |
| V5 | `core-L5`, `ecs-L1`, `core-L8` | `core-L4` | |
| V6 | `ordonnanceur-L0`, `ecs-L3`, `commandes-L1`, `frame-L0`, `reglages-L1` | `core-L5`, `ecs-L1`, `core-L0b` | `ecs-L2` attend une place |
| V7 | `ordonnanceur-L1`, `ecs-L2`, `frame-L1`, `scene-L0`, `commandes-L2` | `ordonnanceur-L0`, `reglages-L1`, `commandes-L1` | `reglages-L3` attend |
| V8 | `ordonnanceur-L2`, `scene-L1`, `reglages-L2`, `core-LT3`, `commandes-L4` | `ordonnanceur-L1`, `commandes-L2`, `ecs-L2` | `commandes-L5`, `reglages-L3` attendent |
| V9 | `ordonnanceur-L3`, `ordonnanceur-L4`, `scene-L2`, `reglages-L4`, `commandes-L5` | `ordonnanceur-L2`, `reglages-L2` | |
| V10 | `ecs-L4`, `frame-L2`, `scene-L3`, `ordonnanceur-L5`, `core-LT4` | `ordonnanceur-L3`, `L4` | `frame-L2` attend aussi `commandes-L1` (seconde passe), déjà fusionné |
| V11 | `ecs-L5`, `scene-L8`, `reglages-L3`, `ordonnanceur-L6` (écriture) | `ecs-L4` | `ecs-L5` attend aussi `ordonnanceur-L2` (troisième passe), déjà fusionné ; `reglages-L3` attend aussi `commandes-L1` (troisième passe), déjà fusionné |
| V12 | `ecs-L6`, `core-LT5` | `ecs-L5`, `core-LT4`, `reglages-L4` | |
| V13 | `frame-L3`, `ecs-L7` | `ecs-L6` | |
| V14 | `core-L6`, `scene-L4`, `frame-L4`, `frame-L5` | `frame-L3`, `ecs-L7` | `frame-L4` attend aussi `frame-L2` (seconde passe), déjà fusionné |
| V15 | `commandes-L3`, `scene-L5`, `frame-L6`, `scene-L6` | `core-L6`, `scene-L4`, `frame-L5` | |
| V16 | `core-L7`, `scene-L10` | `commandes-L3`, `scene-L5`, `scene-L8` | `scene-L10` (seconde passe, la fusion) : il ouvre `scene-L7` et `commandes-L6` |
| V17 | `ecs-L8`, `commandes-L6`, `frame-L7`, `scene-L7` | `core-L7`, `scene-L10`, `reglages-L3` | trois lots dans `examples/p1-simulation`, chacun ses fichiers ; `commandes-L6` attend désormais `scene-L10` (`t3dd merge-driver`) |
| V18 | `ecs-L10`, `commandes-L8`, `core-LT6`, `reglages-L6`, `commandes-L7` | `ecs-L8`, `commandes-L6`, `frame-L7` | `ecs-L10` (DEC-136) en tête : il ouvre `frame-L9` |
| V19 | `frame-L9`, `commandes-L9`, `core-L9`, `ecs-L11`, `ecs-L9` | `ecs-L10`, `commandes-L8`, `frame-L7` | bancs : écrits en parallèle, **mesurés un à un** ; `frame-L8`, `reglages-L7`, `scene-L9` attendent une place |
| V20 | `core-LT7`, `frame-L10`, `frame-L8`, `reglages-L7`, `scene-L9` | `frame-L9`, `scene-L7`, `reglages-L6`, `core-LT6` | `core-LT7` : l'étape `multiplayer-options`, et depuis la seconde passe `toml-1-0` et `scene-canonical` |

**Vagues inchangées à `154fa75`** : les dépendances ajoutées (`scene-L0` et `reglages-L1` sur
`core-L5`, LT2 sur les bancs préparatoires) tombent sur des lots qui les attendaient déjà
(`core-L5` est en V5, `scene-L0` en V7, `reglages-L1` en V6 ; les bancs préparatoires sont
fusionnés avant les validations).

Vingt vagues depuis DEC-136, recalculées sur la table du §1 après la relecture de conformité
(placement par le plus long chemin restant, cinq lots au plus, chaque lot compté pour un temps ;
aucune boucle) (dix-neuf avant : la chaîne `ecs-L8` → `ecs-L10` → `frame-L9` →
`frame-L10` en ajoute une ; seize dans la première version : `core-L0b`, `core-L5` au manifeste
de `ordonnanceur-L0` et `commandes-L3` avant `core-L7` en avaient ajouté trois). Deux de ces
retards ne tiennent qu'à un manifeste, par la règle « une crate naît entière dans son lot » :
ils sont le prix de cette règle, accepté par les designs (`db22750`).
**Seconde passe (2026-11-18)** : toujours vingt vagues et un chemin critique de vingt lots, sur 73
lancements. Les dépendances ajoutées (`frame-L2` sur `commandes-L1` ; `frame-L4` sur `frame-L2` ;
`commandes-L6` sur `scene-L10` et `reglages-L3` ; `scene-L7` sur `scene-L10` ; `core-LT7` sur
`scene-L7`, `reglages-L6` et `commandes-L6` ; `scene-L10` sur `commandes-L1` et `commandes-L2`, relevé
par la relecture de conformité) tombent sur des lots déjà plus tôt dans l'ordre ; le lot neuf
`scene-L10` prend la place libre de V16. Seules bougent les vagues 16 à 20, sans en ajouter une. Les
sept lots qui changent de vague, tous d'une vague plus tard :

| Lot | Avant la seconde passe | Depuis | Pourquoi |
|-----|:---:|:---:|----------|
| `commandes-L6` | V16 | V17 | il attend `scene-L10` (`t3dd merge-driver`) |
| `commandes-L8` | V17 | V18 | il attend `commandes-L6` |
| `core-LT6` | V17 | V18 | il attend `commandes-L6` (`t3dd_cli`) |
| `commandes-L9` | V18 | V19 | il attend `commandes-L6` et `L8` |
| `core-L9` | V18 | V19 | une place libérée plus tard dans sa vague (cinq lots au plus) |
| `frame-L8` | V19 | V20 | idem |
| `reglages-L7` | V19 | V20 | idem |

Calcul refait par un script sur la colonne « Dépend de » du §1, après la relecture de conformité de la
seconde passe : aucune boucle ; l'ordre « avant » est celui du même calcul sans les dépendances de la
seconde passe. **Troisième passe (2026-11-18)** : aucun lot neuf ; trois dépendances nouvelles, demandées par
`ecs.md`, `commandes.md` et `reglages.md` : `commandes-L1` sur `core-L1`, `reglages-L3` sur
`commandes-L1`, `ecs-L5` sur `ordonnanceur-L2` (`scene-L4` attendait déjà `ecs-L5`) ; plus `frame-L0` sur
`core-L0b` (la clé `rustix`). Toutes tombent sur des lots déjà plus tôt dans l'ordre. `commandes-L1` n'attend pas
`ordonnanceur-L2` : `background_job_never_takes_frame_time` s'y joue avec une doublure de la bande de
fond, et pour de vrai à `commandes-L8` (`background_job_on_real_band`), qui attend les deux. Recalculé :
**aucun lot ne change de vague** par rapport à la seconde passe ; vingt vagues, cinq lots au plus, le
même chemin critique de vingt lots, aucune boucle.
Mesures ensuite, une à la fois, machine au repos : `bench/ordonnanceur`,
`bench/alloc-frame`, `bench/journal`, `bench/maths-enveloppe`, `bench/demarrage`, `bench/pool`, les six de
l'ECS (C-4 en tête), `bench/scene-immobile-cpu` (C-5), `bench/frame-pipeline`,
`bench/reglages`, `bench/scene-document`, `bench/commandes-latence`, et, depuis DEC-136,
`bench/ecs-instantane`, `bench/resimulation`, `bench/session-solo`, puis les mesures du
rapport (C-1 avec du vrai code par `dev.build_time.run_series`, cache partagé, compilateur
expérimental).

### 2.3 Ce qui débloque le plus

Chemin critique (vingt lots depuis DEC-136, **inchangé par les seconde et troisième passes**) : `core-L0` → `core-L1` → `core-L3` → `core-L4` →
`core-L5` → `ordonnanceur-L0` → `L1` → `L2` → `L3` → `ecs-L4` → `ecs-L5` → `ecs-L6` → `frame-L3`
→ `core-L6` → `commandes-L3` → `core-L7` → `ecs-L8` → `ecs-L10` → `frame-L9` → `frame-L10` ; une
seconde chaîne de vingt lots partage les dix-neuf premiers et finit par `frame-L9` → `core-LT7`
(l'étape `multiplayer-options`, qui attend le code des options). Avant
DEC-136, il finissait par `ecs-L8` → `reglages-L6` → `reglages-L7` (dix-neuf lots), une vague
plus tôt. Ces lots passent en tête de leur vague ; leur relecture se demande dès leur
livraison.

| Lot | Lots qui en dépendent, directement ou non | Directement | Pourquoi il compte |
|-----|:---:|:---:|--------------------|
| `core-L0` | 72 | 10, et `core-LT2`, qui le nomme pour `serde_json` mais l'attend déjà par `core-LT1` | rien ne part sans lui |
| `core-L1` | 67 | 10 | types de base ; depuis la seconde passe, le temps rationnel, le code temporel, l'horloge murale, `AssetId` |
| `core-L3` | 66 | 5 | mémoire |
| `core-L4` | 65 | 10 | collections ; seul lot de sa vague |
| `core-L0b` | 61 | 9 | clés de cinq designs ; attend les sept validations ; depuis la seconde passe, `frame-L0` l'attend aussi (la clé `rustix`), sans changer de vague |
| `ecs-L1` | 57 | 7 | réflexion : précède `commandes-L1`, `reglages-L1` |
| `core-L5` | 55 | 8 | journal : précède l'ordonnanceur, `ecs-L3`, `frame-L0`, `reglages-L1`, `scene-L0` |
| `commandes-L1` | 45 | **21**, le plus grand nombre (seconde passe : `frame-L2` l'attend aussi, pour `TimeBase`, et `scene-L10` ; troisième passe : `reglages-L3`, pour `StorageBackend`) | registre, frontière, historique, `BackgroundRunner`, et depuis DEC-136 les commandes de jeu (attendues aussi par `ecs-L5`, `frame-L3`, `frame-L9`, `core-LT7`) |
| `reglages-L1` | 41 | 15 | registre de réglages : attendu par la frame, l'ECS, l'ordonnanceur, les commandes |
| `ordonnanceur-L2` (troisième passe) | 39 | 4 | le noyau, la bande de fond et le « zéro fil » : `ecs-L5` l'attend ; `commandes-L8` aussi, par `commandes-L3` ; contre-relecture du 2026-11-19 : la mesure saturée du rapport entre niveaux (deux tests) |
| `ordonnanceur-L3` | 37 | 5 | graphe et nœuds exclusifs |
| `commandes-L2` | 32 | 14 | la macro des commandes ; depuis la seconde passe, `scene-L10` l'attend aussi |
| `frame-L3` | 28 | 5 | lot de service : précède `core-L6`, `core-L7`, `scene-L4` ; contre-relecture du 2026-11-19 : pause avant l'étape (f), crochet de fin d'exécution du lot de pas avec `World::abandon_step` (deux tests) |
| `core-L7` | 17 | 9 | la façade et l'exemple ; depuis la relecture, `frame-L9` l'attend aussi (tests de l'exemple) |
| `ecs-L8` | 8 | 4 | ouvre la chaîne du multijoueur (`ecs-L10`, puis `frame-L9`, `frame-L10`) |
| `ecs-L10` | 4 | 3 | tout le code de l'option `rollback` de l'ECS ; précède `frame-L9`, `ecs-L11`, `core-LT7` |
| `frame-L2` (seconde passe) | 30 | 3 | le conducteur ; depuis la seconde passe, `frame-L4` l'attend aussi (types du rythme des images) ; contre-relecture du 2026-11-19 : l'emplacement de `RunEndHook` (deux tests, aucune dépendance) |
| `scene-L10` (seconde passe) | 9 | 2 | la fusion des scènes ; précède `scene-L7` et `commandes-L6` (`t3dd merge-driver`) ; attend `commandes-L1` et `L2`, fusionnés bien avant |

**Comment ces comptes ont été faits.** Ils sont calculés par un script sur la colonne « Dépend de » du
§1, les sept passes de LT comptées chacune pour un lancement.

- **Contre-relecture du 2026-11-19** (`67ce740`, `40f6081`), sur 73 lancements : aucune dépendance
  ajoutée ni retirée, donc aucun compte ni rang ne change. Les contenus de `ordonnanceur-L1` et `L2`,
  `ecs-L4` et `L5`, `frame-L2` et `L3` sont complétés (§4.5, point 85).
- **Troisième passe (2026-11-18)**, sur 73 lancements : `commandes-L1` gagne un dépendant direct
  (`reglages-L3`) ; `core-L0b` comptait déjà `frame-L0` depuis la contre-relecture de la seconde passe ;
  `ordonnanceur-L2` entre dans la table. Les rangs ne changent pas.
- **Seconde passe (2026-11-18)**, sur 73 lancements, après sa relecture de conformité : `commandes-L1`
  gagne deux dépendants directs (`frame-L2`, pour `TimeBase`, et `scene-L10`) et `commandes-L2` un
  (`scene-L10`) ; les autres comptes ne changent pas, les rangs non plus.
- **Avant elle**, sur 72 lancements, après la relecture de conformité de DEC-136, puis une seconde fois
  après la deuxième relecture : seul `core-L7` avait alors changé, un dépendant direct de plus ;
  `commandes-L1` avait gagné deux dépendants directs (`frame-L9` et `core-LT7`, par les options du
  multijoueur).
- **Avant DEC-136**, les comptes étaient faits sur 67 lancements ; ils sont remplacés.

---

## 3. Conflits de fichiers

### 3.1 Fichiers à plusieurs écrivains

| Fichier | Écrivains | Comment l'éviter |
|---------|-----------|------------------|
| `Cargo.toml` racine, `[workspace.dependencies]` | `core-L0` (« Foundation », « Commands »), `core-L0b` (cinq sections) | `core-L0b` part après la fusion de `core-L0` ; une clé, un auteur. Fermé dans les designs (§4 point 13) |
| `Cargo.toml` racine, `members` | `core-L7` (l'exemple), `core-LT2` (`bench/shared`), `core-LT4` (`tools/conformity`) | chacun **son entrée** ; l'agent qui conduit raccorde à la fusion (DEC-082) ; les crates neuves entrent par `crates/*` |
| `Cargo.lock` | tous | committé tel que Cargo l'écrit ; raccordé à chaque fusion |
| `tools/crates.tsv`, `docs/architecture/crates.md` | `core-L0` seul (six lignes) | fermé |
| `xtask/**`, `tools/check.sh`, `.github/workflows/ci.yml`, `docs/manual/workspace-tools.md` | `core-LT` seul | jamais deux passes à la fois |
| `bench/shared/**` et les tests de listes de `bench/*/src/main.rs` | les lots de bancs préparatoires jusqu'à la fusion de `core-LT2`, puis `core-LT` seul (`workspace.md:1615-1620`) | LT2 après la fusion de tous les bancs préparatoires (§4.3 point 39, fermé ; `workspace.md` §15.5) ; un lot de bancs de P1 qui a besoin d'y changer quelque chose le demande à LT |
| `tools/check-conformite.sh`, section « Licences » comprise, et `tools/conformity/**` | `core-LT` (`core.md` §14, demande D5 faite) ; `core-LT4` retire le script | selon la réponse du mainteneur à A2 (`workspace.md:1320`) : la section disparaît (l'étape `deny` la couvre), ou passe dans `tools/conformity/` avant le retrait |
| `crates/t3dd_scene/Cargo.toml` (**exception de manifeste**) | `scene-L0` (tout le manifeste, sans `t3dd_module`), puis `scene-L7` (la seule ligne `t3dd_module`) | lots successifs du même design, jamais en même temps ; `scene-L7` attend `core-L6`, qui crée `t3dd_module` (`scene.md` §10, §14) |
| `crates/t3dd_settings/Cargo.toml` et `src/lib.rs` (**exception de manifeste**) | `reglages-L1` (tout le manifeste, sans `t3dd_settings_macros` ; `lib.rs`), puis `reglages-L2` (la seule ligne `t3dd_settings_macros` et la ligne de réexportation de `lib.rs`) | lots successifs du même design, jamais en même temps ; `reglages-L2` crée la crate (`reglages.md` §14) |
| `docs/manual/README.md` (table « Pages ») | `commandes-L6`, `reglages-L4`, `frame-L6`, `frame-L9` (`rewind.md`, DEC-136), `scene-L7` y ajoutent chacun une page, aucun ne possède l'index | l'implémenteur rend la ligne dans son message ; l'agent qui conduit l'ajoute sur `develop` après la fusion |
| `bench/README.md` (table « Bancs prévus ») | les lots de bancs | même traitement |
| `docs/plan/ETAT.md` | l'agent qui conduit seul | jamais dans un arbre de lot |

Dans une crate, les §14 règlent le partage par coquilles (`ordonnanceur-L2`, `ecs-L3`,
`frame-L0`, `scene-L0`, `reglages-L1`) et par un seul propriétaire du manifeste, qui déclare
d'emblée toutes les dépendances (`ordonnanceur-L0`, `ecs-L3`, `frame-L0`, `scene-L0`,
`reglages-L1`, `core-L7` pour l'exemple) ; une dépendance qui manque s'ajoute par un
correctif de ce propriétaire. Seules exceptions : les deux lignes de crate neuve ci-dessus
(`t3dd_module` à `scene-L7`, `t3dd_settings_macros` à `reglages-L2`).

### 3.2 Lots qui ne peuvent pas tourner ensemble

- `core-L0` et `core-L0b` (le `Cargo.toml` racine) ; `core-L7`, `core-LT2` et `core-LT4`
  peuvent tourner ensemble (entrées distinctes de `members`), mais ne se lancent pas en même
  temps qu'un lot qui touche `[workspace.dependencies]` (`core-LT2` et `core-LT4` ne tournent
  de toute façon pas ensemble : jamais deux passes à la fois).
- `scene-L0` avec `scene-L7`, `reglages-L1` avec `reglages-L2` (manifeste partagé) : jamais
  ensemble, ce que leurs dépendances imposent déjà.
- Les sept passes de `core-LT` entre elles.
- `core-LT2` et tout lot de banc (préparatoire ou de P1) ouvert.

### 3.3 `examples/p1-simulation` : fichiers et propriétaires

Tranché par l'agent qui conduit et écrit dans les designs (`core.md:2656`,
`core.md:2661-2678`) : **`core-L7` crée l'exemple** et crée vides les fichiers des autres
lots (une fonction d'entrée vide et un commentaire de module, appelés par `main.rs` avec une
signature que fixe la façade) ; chacun est au lot nommé dès la fusion de `core-L7`, qui n'y
touche plus. Les fichiers neufs des autres lots sont créés par eux.

| Fichier | Propriétaire | Créé par | Source |
|---------|--------------|----------|--------|
| `Cargo.toml` (toutes les dépendances d'emblée, correctifs par `core-L7` seul) | `core-L7` | `core-L7` | `core.md:2656` |
| `src/main.rs`, `README.md` | `core-L7` | `core-L7` | `core.md:2656` |
| `src/engine_modules.rs` (généré) | `core-L7` | `core-L7` | `core.md:2656` |
| `tests/alloc_frame.rs`, `tests/alloc_per_task.rs` (C-2) | `core-L7` | `core-L7` | `core.md:2656` |
| entrée de l'exemple dans `members` du `Cargo.toml` racine | `core-L7` | `core-L7` | `core.md:2713` |
| `src/world_demo/**` (coquille `mod.rs`) | `ecs-L8` | `core-L7` | `core.md:2667`, `ecs.md:2993` |
| `src/scene_demo/**` (coquille `mod.rs`) | `scene-L7` | `core-L7` | `core.md:2668`, `scene.md:2538` |
| `scenes/**` (coquille `scenes/.gitkeep`) | `scene-L7` | `core-L7` | `core.md:2669`, `scene.md:2538` |
| `src/output_stage.rs` | `frame-L7` | `core-L7` | `core.md:2670`, `frame.md:1903` |
| `scripts/frame-replay.jsonl` | `frame-L7` | `frame-L7` (neuf) | `frame.md:1903`, `core.md:2676` |
| `tests/replay.rs` | `frame-L7` | `frame-L7` (neuf) | `frame.md:1903`, `core.md:2677` |
| `tests/frame_transitions.rs` | `frame-L7` | `frame-L7` (neuf) | `frame.md:1904`, `core.md:2679` |
| `tests/pairing.rs` (DEC-136 : `solo_matches_paired`, `local_pair_role_starts_a_pair`, `script_and_ui_same_player_in_pair`, sur l'exemple construit avec `multiplayer-test`) | `frame-L9` | `frame-L9` (neuf) | `frame.md` §12, §14 |
| `settings/project.toml` | `reglages-L6` | `core-L7` | `core.md:2671`, `reglages.md:2158` |
| `tests/settings_integration.rs` | `reglages-L6` | `reglages-L6` (neuf) | `reglages.md:2161`, `core.md:2680` |
| `tests/commands_end_to_end.rs`, `tests/shipped_outputs.rs` | `commandes-L8` | `core-L7` | `core.md:2672-2673`, `commandes.md:2766` |
| `scripts/commandes-demo.jsonl` | `commandes-L8` | `core-L7` | `core.md:2674`, `commandes.md:2740` |
| `settings/platforms/*.toml`, `scripts/reglages-demo.jsonl` | `reglages-L6` | `reglages-L6` (neufs) | `reglages.md:1747`, `reglages.md:2161`, `core.md:2680-2682` (« tout `settings/**` de l'exemple est à `reglages-L6` ») |

Les fichiers neufs de `frame-L7`, de `frame-L9` et de `reglages-L6` le sont chacun à un
seul lot : aucun conflit. `ecs-L8`, `frame-L7`, `frame-L9`, `scene-L7`, `reglages-L6`,
`commandes-L8` attendent la fusion de `core-L7`.

---

## 4. Incohérences entre les §14

### 4.1 Les 24 de la première version

| # | Objet | État | Où elle est fermée |
|---|-------|------|--------------------|
| 1 | ligne `t3dd_settings_macros` et squelette | **fermée** | `core.md:2648` (six lignes), `reglages.md:2136-2139` (pas de squelette régénéré) |
| 2 | règle des `lib.rs` vides de `core-L0` citée par `ecs.md` | **fermée** | `ecs.md:3010-3013` |
| 3 | `core-L0` et la validation de `commandes.md` | **fermée** | `core.md:2648`, `commandes.md:2724` |
| 4 | `TrackId`, `TickIndex` dans `core-L1` | **fermée** dans les §14 | `core.md:2650`, `commandes.md:2759` ; reste l'esquisse de `reglages.md:1212` (point 36) |
| 5 | boucle de `core-L6`, deux tests de l'hôte des modules | **fermée** | `core.md:2655`, `ordonnanceur.md:2628`, `ordonnanceur.md:2642-2643`, `frame.md:1899`, `commandes.md:2749-2753` |
| 6 | `core-L8` et l'outil `t3dd` | **fermée** | `core.md:2657`, `commandes.md:2754-2755` |
| 7 | `ecs-L5` sans `commandes-L1` | **fermée** | `ecs.md:2990` |
| 8 | dépendances de `frame-L3`, `frame-L4` | **fermée** | `frame.md:1899-1900` |
| 9 | fichiers de `reglages-L6` ; « livré » | **fermée** | `reglages.md:2158`, `reglages.md:2165-2176` ; `ecs.md:2993`, `scene.md:2538` ; suite au point 31 |
| 10 | noms de lots dans `scene.md` | **fermée** | `scene.md:2531-2535` |
| 11 | « mécanisme de `reglages.md` », « fusionnées » | **fermée** | `ordonnanceur.md:2630`, `frame.md:1902` |
| 12 | C-9 sur `p1-simulation` à `reglages-L4` | **fermée** | `reglages.md:2156`, `reglages.md:2158` |
| 13 | auteurs des clés de `[workspace.dependencies]` | **fermée** | `core.md:2648-2649`, `core.md:2710-2712`, `ordonnanceur.md:2625`, `ecs.md:2963-2971`, `reglages.md:2139-2143`, `scene.md:2510-2517`, `commandes.md:2721-2729` ; suite au point 28 |
| 14 | bancs de `core.md`, fichiers des tests C-2 | **fermée** | `core.md:2658` (`core-L9`), `core.md:2656` |
| 15 | `ci.yml` hors de LT ; section « Licences » | **fermée** | `core.md:2659` ; « Licences » : point 30, fermé |
| 16 | `bench/shared` | **fermée** | `core.md:2659`, `workspace.md:1349` ; recouvrement : point 29, fermé |
| 17 | réglages de projet de `frame-L7` | **fermée** | `frame.md:1906-1910`, `reglages.md:2158`, `reglages.md:2178-2179` |
| 18 | propriétaire de l'exemple | **fermée** | `core.md:2656`, `core.md:2661-2678` ; `ETAT.md:429` le dit encore « à fixer » (point 37) |
| 19 | manifeste de `t3dd_ecs` | **fermée** | `ecs.md:2988` |
| 20 | réglages de `commandes.md` | **fermée** | `commandes.md:2743-2747`, `core.md:2656`, `reglages.md:2171` ; phrase périmée (point 33) |
| 21 | fichiers de tests de `frame`, de `reglages-L6` | **fermée** | `frame.md:1891-1892`, `reglages.md:2158` |
| 22 | « réveil armé » | **fermée** | `core.md:2654` |
| 23 | ordonnanceur et conducteur dans `core-L7` | **fermée** | `core.md:2656` |
| 24 | `os.user_data_dir` dans `ETAT.md` | **fermée** | `ETAT.md` (ligne retirée par `e26283b`) |

### 4.2 Les 14 de la deuxième version

Toutes **fermées** par `db22750` (numéros de ligne à ce commit).

| # | Objet | Où elle est fermée |
|---|-------|--------------------|
| 25 | `t3dd_link` dans le manifeste de l'exemple | `core.md:2658` : `core-L7` attend `commandes-L3` |
| 26 | manifestes qui nomment une crate neuve | `frame.md:1897` (`frame-L0` attend `core-L5`) ; `ordonnanceur.md:2626` (`ordonnanceur-L0` attend `core-L4`, `core-L5`) |
| 27 | `commandes-L7`, `commandes-L2` | `commandes.md:2779` (`core-LT3`) ; `commandes.md:2774` (`core-L0b`) |
| 28 | clés de LT4 | `workspace.md:1387` (`core-L0b`) ; `core.md:2698` |
| 29 | propriété de `bench/shared` | `workspace.md:1615-1620` (bancs préparatoires jusqu'à LT2, LT seul ensuite) ; suite au point 39, fermé |
| 30 | section « Licences » | `workspace.md:1320` (A2), `workspace.md:1387` ; dépend de la réponse du mainteneur à A2 |
| 31 | branchement des réglages | `core.md:2657` (`core-L6` dépend de `reglages-L1`, reprend S3, copies, annuaire), `core.md:2658` (`core-L7`) ; `frame.md:1898`, `1900`, `1901`, `1903` (`frame-L1`, `L3`, `L4` dépendent de `reglages-L1` ; `L6` sans `frame.set_fixed_step`) |
| 32 | `core-L0b` en une passe | gardé en une passe (décision de l'agent qui conduit) : sans effet, `commandes-L1` et `reglages-L1` attendent déjà les sept validations |
| 33 | nom `CommandCoreSettings` | `commandes.md:2759` |
| 34 | fichiers de plateforme et script des réglages | `reglages.md:1747`, `reglages.md:2161` |
| 35 | fichiers neufs de l'exemple | `core.md:2678-2682` |
| 36 | `TrackId` dans `reglages.md` | `reglages.md:1212` (`pub use t3dd_base::{TrackId, TickIndex}`) |
| 37 | `ETAT.md` sur l'exemple | `ETAT.md:428` (`a4accdb`) |
| 38 | LT6 sans identifiant | `workspace.md:1390` (`commandes-L6`) ; `core.md:2703` aussi (point 41, fermé) |

### 4.3 Les trois de la troisième version

Toutes **fermées** par `154fa75` (numéros de ligne à ce commit).

| # | Objet | Où elle est fermée |
|---|-------|--------------------|
| 39 | LT2 et les bancs préparatoires | `workspace.md:1386` (colonne « Dépend de » de LT2), `workspace.md:1617` et `core.md:2706` : LT2 attend la fusion de **tous** les lots de bancs préparatoires de P1 ; la raison fausse (« donc mesurés ») est retirée ; LT1 n'attend que les designs |
| 40 | `core.md` : « Points signalés à l'agent qui conduit » | `core.md:2705-2711` : le paragraphe ne laisse plus que la règle de `bench/shared` et la section « Licences » (A2), l'une et l'autre tranchées ; `core.md` n'est plus périmé |
| 41 | `core.md` : dépendance de LT6 | `core.md:2703` : `commandes-L6` (`t3dd_cli`), comme `workspace.md:1390` |

Reportés sans numéro de `154fa75` (déjà dans la table du §1 et le §3) :

- `scene-L0` attend aussi `core-L5` (`t3dd_journal` au manifeste) et ne nomme plus
  `t3dd_module` ; `scene-L7` en ajoute la ligne (exception écrite, `scene.md` §10, §14).
- `reglages-L1` attend aussi `core-L5` ; `reglages-L2` ajoute `t3dd_settings_macros` au
  manifeste de `t3dd_settings` et une réexportation à `lib.rs` (exception écrite,
  `reglages.md` §14).
- `reglages-L6` possède aussi `settings/platforms/*.toml` et `scripts/reglages-demo.jsonl`
  de l'exemple, créés par lui (`reglages.md` §14).
- `core-LT4` ajoute l'entrée `tools/conformity` à `members` : trois écrivains de la ligne
  (`core-L7`, `core-LT2`, `core-LT4`), chacun son entrée (`core.md:2720`).

Les numéros de ligne du §4.1 sont ceux de `e26283b`, ceux du §4.2 de `db22750`.

Aucun lot ne fournit deux fois la même chose ; aucune boucle de dépendances (vérifié par le
calcul des vagues sur la table du §1).

### 4.4 Ce que DEC-136 change au découpage (2026-11-18)

Les sept §14 sont amendés pour le multijoueur par défaut (DEC-136 et sa précision par le
mainteneur), puis repris sur la relecture de conformité du même jour. Ce qu'il faut savoir pour
lancer :

| # | Objet | Où c'est écrit |
|---|-------|----------------|
| 42 | quatre lots neufs : `ecs-L10` (tout le code de l'option `rollback` de `t3dd_ecs`), `ecs-L11` (banc `bench/ecs-instantane`), `frame-L9` (tout le code des options `paired-tracks` et `rollback` de `t3dd_frame`), `frame-L10` (bancs `bench/resimulation`, `bench/session-solo`) ; et une passe neuve de LT, `core-LT7` (l'étape `multiplayer-options`) | `ecs.md` §14, `frame.md` §14, `core.md` §14 ; table du §1 |
| 43 | **aucune boucle entre lots** : les lots du socle (`ecs-L4`, `L5`, `L6` ; `frame-L1`, `L2`, `L3`) ne posent que des points d'accroche génériques, sans code d'option ; tout le code des options est à `commandes-L1`, `ecs-L10`, `frame-L9` ; le test du rôle `local_pair` avec l'option est à `frame-L9`, celui des refus à `core-L7` ; l'étape qui construit les crates avec et sans leurs options est à `core-LT7`, après les lots qui les écrivent | `ecs.md` §3.17, `frame.md` §3.15, `core.md` §3.12 ; vérifié par le calcul du §2.2 |
| 44 | fichiers neufs, un propriétaire chacun : `crates/t3dd_ecs/src/rollback/**` (coquille créée par `ecs-L3`, à `ecs-L10` ensuite), `crates/t3dd_frame/src/pairing/**`, `src/resim/**` et `src/effects/**` (coquilles de `frame-L0`, à `frame-L9` ensuite) ; leurs tests `tests/l10_*.rs` et `tests/l9_*.rs` ; trois dossiers de bancs | `ecs.md` §14, `frame.md` §14 |
| 45 | options de crates : `rollback` (`t3dd_command`, `t3dd_ecs`, `t3dd_frame`), `replication` (`t3dd_ecs`), `paired-tracks` (`t3dd_command`, `t3dd_frame`) ; chacune déclarée par le lot qui possède le manifeste (`commandes-L1`, `ecs-L3`, `frame-L0`), éteinte par défaut ; l'exemple les prend par son option `multiplayer-test` (`core-L7`, seul auteur du manifeste de l'exemple) | `commandes.md` §14, `ecs.md` §14, `frame.md` §14, `core.md` §14 |
| 46 | dépendances nouvelles : `frame-L10` attend aussi `scene-L7` (la scène de l'exemple) et `ecs-L8` (la commande de jeu `demo.move`) ; `scene-L4` ne lit pas l'annuaire des modules (il reçoit la liste `ModulesNotHosted`, que `scene-L7` remplit), donc son manifeste n'a pas à nommer `t3dd_module` ; `core-L8` prouve la marque sur un jeu d'essai, l'exemple est vérifié par `core-LT6` | table du §1 |
| 47 | contenus complétés, sans fichier nouveau : `core-L1`, `L2`, `L6`, `L7`, `L8`, `LT1`, `LT6` ; `commandes-L1`, `L2` ; `ordonnanceur-L3`, `L6` ; `ecs-L3` à `L6`, `L8` ; `frame-L0` à `L3`, `L6` ; `reglages-L1`, `L2`, `L4` ; `scene-L0`, `L4`, `L7` | table du §1, marques « DEC-136 » |
| 48 | vingt vagues et un chemin critique de vingt lots qui finit par `ecs-L8` → `ecs-L10` → `frame-L9` → `frame-L10` ; comptes de dépendants refaits sur les 72 lancements | §2.2, §2.3 |
| 49 | le module réseau pris par défaut dans un nouveau projet, `server` non : tranché (DEC-147, question 13 de `core.md` close) ; sans effet sur l'ordre | `core.md` §3.2, §3.12, §13 |
| 50 | **fermé à la seconde passe** : `core-LT7` est décrite dans `core.md` §14, et `workspace.md` §14 la nomme depuis la seconde passe d'amendement (sept passes, ligne LT7) | `core.md` §14 ; `workspace.md` §14 |
| 51 | deuxième relecture de conformité : une paire a **un** miroir en P1 (`frame.pairing.max_mirrors` retiré) ; l'estampille, `(source, seq)` compris, est copiée sans changement ; joueurs, réglages et chargements entrent au même pas dans les deux mondes ; nouveaux points d'accroche (`TrackGroup` à `frame-L1`, `BoundaryHook` et `SettingsFanout` à `frame-L3`, reprise par groupe à `frame-L6`) ; `frame-L9` attend aussi `core-L7` et crée `examples/p1-simulation/tests/pairing.rs` (§3.3) ; `scene-L7` refuse un chargement dans une paire en marche ; `core-L9` porte cinq bancs (`bench/pool`, DEC-129) | `frame.md` §3.15, §14 ; `commandes.md` §3.16 ; `scene.md` §3.18 ; table du §1 |
| 52 | troisième relecture : la pause d'un groupe arrête ses pistes à un pas commun, `frame.step` avance tout le groupe (`frame-L6`, test `group_pause_stops_at_common_step`) ; la marche liée borne l'avance du miroir à deux lots, d'où la capacité de la `PairQueue` ; `frame.resim.enable` ne change pas le jeu et est refusée dans un groupe ; les marqueurs des options sont lus par leur code, un lot chacun (`commandes-L1`, `ecs-L3`, `ecs-L10`, `frame-L9`) ; DEC-168 (un miroir en P1, jeu entre deux ordinateurs sans serveur externe en P9) et DEC-169 (chargement dans une paire en pause) reportés ; aucune dépendance nouvelle | `frame.md` §3.15, §12, §14 ; `commandes.md` §3.16, §9.4 ; `ecs.md` §3.17.1 ; `scene.md` §3.18 |
| 53 | quatrième relecture : la marche liée se règle en pas, dans les deux sens, par le crochet de la paire (`LotChoice::NotYet`, redemandé à la fin de chaque lot de pas de l'autre piste) : l'autorité ne joue que des pas finis par le miroir, le miroir ne prend jamais plus de 2J pas d'avance, et la paire ne peut pas se bloquer (preuve dans `frame.md` §3.15, test `pair_lockstep_never_deadlocks`) ; ne se photographie et ne se remet que ce qu'une rafale rejoue (les entités `Predicted`) ; aucune dépendance nouvelle | `frame.md` §3.15, §4, §12 ; `ordonnanceur.md` §3.22 ; `ecs.md` §3.17.2 |
| 54 | cinquième relecture : portée du retour choisie à `frame.resim.enable` (`all` par défaut d'une autorité locale, sans marquage ; `marked` pour P9), commutateur basculé dans la fenêtre traité (`ecs-L10`), J de l'autorité et une seule horloge dans une paire (`frame-L9`) ; aucune dépendance nouvelle | `frame.md` §3.15 ; `ecs.md` §3.17.2 |
| 55 | sixième relecture : règle de la portée `all` sur les descripteurs, vérifiée à l'activation et à chaque compilation (`TrackHook::validate_graph`, `frame-L2`/`frame-L3`) ; un écrivain structurel dit ce qu'il touche (`ecs-L6`) ; rembobinage en une commande (`frame.rewind.from_start`) et page `docs/manual/rewind.md` neuve (`frame-L9`) ; horloge du miroir imposée à l'autorité ; banc de la photo dans les deux portées (`ecs-L11`) ; aucune dépendance nouvelle | `frame.md` §3.15 ; `ecs.md` §3.8, §3.17.2 ; `reglages.md` §3.17 |
| 56 | septième relecture : troisième point d'accroche générique à `ecs-L5`, le contrôle des enregistrements au nœud de plan (origine donnée par la voie), branché par `ecs-L10` ; `frame.rewind.from_start` posé au lancement seulement (`script.run {rewindable}` retiré) ; `Placement` et `ParentLink` `predicted` (`ecs-L7`), démonstration rembobinable (`ecs-L8`) ; aucune dépendance nouvelle | `ecs.md` §3.8, §3.17.1, §14 ; `frame.md` §3.15, §9 |
| 57 | huitième relecture : `GlobalPlacement` `predicted` et la propagation prédite (`ecs-L7`), la phase `react` gardée dans le graphe de resimulation, la publication qui suit un retour marquée téléportation, le plancher monté au dernier lot de création (`ecs-L10`, `ecs.rollback_before_load`) ; aucune dépendance nouvelle | `ecs.md` §3.17.2, §14 ; `frame.md` §3.15, §12 |
| 58 | neuvième relecture : l'origine d'un lot de création (`BatchOrigin`, `ecs-L5`), marquée par qui l'applique (`scene-L4` : `Service { owner: "scene" }`) ; seul un lot de service fait monter le plancher (`ecs-L10`) ; systèmes dérivés sans filtre d'entités (`ecs-L6`, la propagation à `ecs-L7`) ; limite pour P6 écrite (`ecs.md` §3.17.2, §13) ; aucune dépendance nouvelle | `ecs.md` §3.8, §3.17, §14 ; `frame.md` §3.15 ; `scene.md` §14 |
| 59 | dixième relecture : un lot `World` se coupe par un compte (`ecs.apply.world_batch_rows_per_step`, réglage `simulation`, jamais d'après la machine), un lot `Service` au budget d'horloge (`ecs-L5`) ; l'origine s'écrit une fois par application ; `ModuleName` au socle (`core-L1`) pour nommer le service ; l'étape (e) du nœud 1 applique des lots `Service` ; aucune dépendance nouvelle | `ecs.md` §3.8, §9 ; `core.md` §4 ; `frame.md` §12 |
| 60 | onzième relecture : seconde borne en octets des lots du jeu et durée surveillée, entrée de journal par lot sous l'option `rollback` (`ecs-L5`) ; éditions et projections vers une paire en marche refusées (`scene-L7`, `scene.pair_running`) ; limite écrite : une partie éditée en direct ne se rembobine pas avant sa dernière édition ; `bench/ecs-structure` mesure des lignes lourdes (`ecs-L9`) ; aucune dépendance nouvelle | `ecs.md` §3.8, §3.17.2, §9 ; `scene.md` §3.18 ; `frame.md` §3.15 |


### 4.5 Ce que les seconde et troisième passes changent au découpage (2026-11-18)

| # | Objet | Où c'est écrit |
|---|-------|----------------|
| 61 | **un lot neuf**, `scene-L10` (fusion à trois voies, DEC-143) : `src/merge/**`, `tests/merge.rs`, fichiers neufs, un seul propriétaire ; `scene-L0` déclare le module `merge` dans `lib.rs` ; `scene-L7` et `commandes-L6` l'attendent | `scene.md` §14 ; table du §1.7 |
| 62 | dépendances nouvelles : `frame-L2` sur `commandes-L1` (`TimeBase`) et sur les réponses de `prep-image-par-image` ; `frame-L4` sur `frame-L2` (types de `src/pacing/`, que `frame-L2` possède) ; `commandes-L6` sur `scene-L10` et `reglages-L3` ; `core-L1` sur les réponses de `prep-temps-rationnel` ; `core-LT7` sur `scene-L7`, `reglages-L6`, `commandes-L6` (étapes `toml-1-0` et `scene-canonical`) ; aucune boucle | `frame.md` §14, `core.md` §14, `workspace.md` §14 ; table du §1 |
| 63 | coquilles neuves de `frame-L0` : `src/pacing/mod.rs`, `src/clock_source/mod.rs` (à `frame-L2` ensuite), `src/family/mod.rs` (à `frame-L3` ensuite) | `frame.md` §14 |
| 64 | clés de dépendances neuves, aucun autre auteur : `core-L0` (`mimalloc` dernière 3.x, `memmap2`, `bytemuck`, `rmcp = "=3.11.0"`, `uds_windows`, `clap_complete = "=4.6.12"`), `core-L0b` (`rustix`, une clé pour `ordonnanceur.md` et `frame.md`) ; `arc-swap` et `fearless_simd` restent hors du workspace (bancs) | `core.md` §10, §14 ; `ordonnanceur.md` §10 |
| 65 | `AssetId` (T-IO-3) écrit dans `t3dd_base` par `core-L1`, réexporté par `t3dd_ecs::identity` (`ecs-L3`) | `core.md` §3.3 |
| 66 | contenus complétés, sans fichier nouveau hors de ceux ci-dessus : marques « seconde passe » dans les tables du §1, pour les sept designs | table du §1 |
| 67 | bancs préparatoires nouveaux ou étendus, chacun avec sa fiche dans `docs/plan/P1-bancs-preparatoires/` (écrites, `5ba746a`) ; `prep-commandes-recherche` et `prep-scene-fusion` en deux temps, avant la porte puis un verdict sur notre code | §1.8 |
| 68 | toujours vingt vagues et un chemin critique de vingt lots ; 73 lancements | §2.2, §2.3 |
| 69 | la question A10 de `workspace.md` (le lecteur indépendant de TOML 1.0) est close par DEC-189 : `tomllib` de Python, outil de contrôle seulement ; elle ne retient plus `core-LT7` | `workspace.md` §15.17 |
| 70 | relecture de conformité de la seconde passe : `scene-L10` attend aussi `commandes-L1` et `commandes-L2` ; vagues inchangées, sept lots d'une vague plus tard que dans l'ordre d'avant la seconde passe (§2.2) | §1.7, §2.2, §2.3 |
| 71 | propriété des fichiers écrite : `frame-L2` possède `src/pacing/**` et `src/clock_source/**`, `frame-L3` `src/family/**` | §1.5, §5.5 ; `frame.md` §14 |
| 72 | tests déplacés vers le lot qui a ce qu'ils demandent : `timecode_source_is_a_time_base` (`frame-L2` → `L6`), `family_quota_is_recorded_and_replayed` (`frame-L3` → `L6`), `debug_tools_change_nothing` (`frame-L7` → `L9`), `absent_facts_are_reported` et `realtime_audio_refusal_is_visible` (`ordonnanceur-L1` → `L5`, un test sur la valeur reste à L1) ; `blocked_module_says_why` (`core-L6`) et `background_yields_when_hot` (`ordonnanceur-L4`) écrits avec un double des faits, sans `setting.fact.simulate` | §1.1, §1.3, §1.5 ; `core.md`, `ordonnanceur.md`, `frame.md` §12 et §14 |
| 73 | tests nouveaux d'`ecs.md` et de `commandes.md` : `timecode_format_mismatch_refused` (`commandes-L1`), `timecode_field_without_format_refused` (`ecs-L2`), à `ecs-L6`, `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order` et un test de compilation refusée pour un nom de famille hors grammaire (le nom est un `NameKey` vérifié dès la compilation, message qui cite `base.name_key_invalid`) ; de `frame.md` : `family_substeps_run_n_times`, `family_duplicate_refused` (`frame-L3`) | §1.2, §1.4, §1.5 |
| 74 | étape de CI `xarch-identity` (demande d'`ecs.md`, B5) à `core-LT7` : arm64, x86-64, `wasm32-wasip1` sous `wasmtime` | §1.1 ; `workspace.md` §14, §15.17 |
| 75 | consigne de lancement de `scene-L10` écrite | §5.7 |
| 76 | « Dépend de » alignés sur §1.8 : `core-L0` (B1 de `prep-memoire`), `scene-L1` (`prep-pistes`), `scene-L10` (`prep-scene-fusion`, partie avant la porte), `commandes-L9` (verdict de `prep-commandes-recherche`) | §1, §1.8 |
| 77 | **troisième passe (2026-11-18)** : aucun lot neuf ; contenus et tests ajoutés à `core-L0`, `L1`, `L2`, `L4`, `L6`, `L8`, `LT1`, `LT6`, `ordonnanceur-L1`, `L3`, `L4`, `L5`, `frame-L3`, `L4`, `L6`, `L9` (études de l'audio, de l'interface, des grands mondes, des effets, du code de jeu et de l'éditeur) | §1 ; les §13 de `core.md`, `ordonnanceur.md`, `frame.md` ; `workspace.md` §15.18 |
| 78 | le crochet d'échange du code se teste à `frame-L3` avec un double (`t3dd_module` vient après) ; l'entrée datée d'une cellule à `frame-L9`, qui attend déjà `ecs-L10` ; trois dépendances nouvelles, demandées par l'autre moitié (`commandes-L1` sur `core-L1`, `reglages-L3` sur `commandes-L1`, `ecs-L5` sur `ordonnanceur-L2` ; `scene-L4` attendait déjà `ecs-L5`) ; `commandes-L1` n'attend pas `ordonnanceur-L2` (doublure, puis `background_job_on_real_band` à `commandes-L8`) : vingt vagues, chemin critique de vingt lots, aucun lot ne change de vague (§2.2, §2.3, recalculés) | §2 |
| 79 | banc préparatoire neuf `prep-panne-systeme`, fiche à écrire | §1.8 |
| 80 | remarque de la contre-relecture : `ordonnanceur-L6` attend les réponses de `prep-ordonnanceur` D ; `reglages-L1` porte la forme facultative `Option<T>` et ses deux tests | §1.3, §1.6 |
| 81 | export web (DEC-211, DEC-212, DEC-215) : `ThreadProvider` et zéro fil à `ordonnanceur-L2` ; image conduite par l'hôte à `frame-L2` ; budget par classe d'appareil et mémoire qui ne revient pas au système à `core-L3` ; faits d'hôte à `core-L7` ; profil `web-release` à `core-L0` ; étapes `web-target` et `toolchain-isolation` à `core-LT1` ; aucun coût pour un jeu natif | §1 ; `core.md` §3.16 point 8, `ordonnanceur.md` §3.24 point 6, `frame.md` §3.17 point 9, `workspace.md` §15.18 |
| 82 | table de l'autre moitié reprise (tests de `ecs`, `scene`, `commandes`, `reglages`) ; options `cell-key-128` et `full-photo` au manifeste d'`ecs-L3`, étape `ecs-options` à `core-LT7` ; banc `prep-monde-cle` avant `ecs-L3` | §1, §1.8 ; `workspace.md` §15.18 |
| 83 | relecture de conformité de la troisième passe : lignes T-WEB et T-EDI citées ; mode conduit par l'hôte pour les deux chemins ; plafonds de rechargement par rapport au pas (`frame.reload.max_pause_steps`, `frame.reload.snapshot_max_permille`) ; mesures de `prep-frame-attente` (commit `838186d`) reportées dans `frame.md`, avec `frame.publish.threads` à `frame-L4` et, avant la porte, la partie A rejouée en classe `critical` et la partie D au calme ; aucune dépendance nouvelle | `frame.md`, `core.md`, `ordonnanceur.md`, `workspace.md` |
| 84 | mesures de `prep-ordonnanceur` (commit mesuré `51bdf39`, versé en `6312072`, machine de mesure seulement) : sonde de vitesse à `ordonnanceur-L1` (boucle, rapport, second indice), `L2` (sur un worker qui va dormir, porte « en vol », hystérésis, extinction), `L5` (rapport, sujets, réglages) ; `conductor_never_runs_the_probe` à `frame-L2` ; étalonnage après un court sommeil à `ordonnanceur-L6` ; remesures au calme, E2 sur secteur et parties de la seconde passe au §1.8, avant la porte ; aucune dépendance nouvelle | §1.3, §1.5, §1.8 ; `ordonnanceur.md` §3.25 |
| 85 | **contre-relecture des designs (2026-11-19)** : aucun lot neuf, aucune dépendance neuve ; contenus complétés et neuf tests nommés : `ordonnanceur-L1` (coupure en deux groupes, fait `cpu.level_ratio` absent faute de séparation, sonde bloquée sans repli chiffré : `level_ratio_measured_with_probe_loop`, `probe_blocked_when_level_ratio_unmeasured`), `ordonnanceur-L2` (mesure saturée du rapport : `level_calibration_after_spin_calibration_never_together`, `level_remeasure_waits_for_nothing_in_flight`), `ecs-L4` (`World::abandon_step` : `abandoned_step_leaves_step_state`), `ecs-L5` (`trim_nodes`, sans test nouveau nommé), `frame-L2` (`RunEndHook` : `run_end_hook_called_on_worker_before_deposit`, `run_end_hook_empty_costs_nothing`), `frame-L3` (pause avant l'étape (f), `abandon_step` sur `Failed` : `paused_run_never_opens_step`, `failed_step_closed_before_world_returns`) ; repli chiffré du rapport retiré | §1 ; `ordonnanceur.md`, `ecs.md`, `frame.md` §14 |

---

## 5. Consignes de lancement

Modèle : `docs/agents/README.md`, « Implémenter un lot ». Chaque consigne se donne telle
quelle, au modèle `opus` (DEC-084, DEC-120), dans un arbre neuf parti du dernier `develop`.
Les lots de bancs vont à un agent de mesures, `opus` lui aussi parce qu'il écrit un banc ;
il n'en lance pas la mesure. Avant chaque lancement : le design est `VALIDÉ`, chaque lot de
la colonne « Dépend de » est fusionné.

### 5.1 `core.md`

**core-L0**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Les designs `docs/design/core.md` et `docs/design/commandes.md` sont `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L0`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L0 : uniquement `tools/crates.tsv` (les six lignes), `docs/architecture/crates.md` (régénéré par `tools/gen-carte-crates.sh`) et les sections « Foundation » et « Commands » de `[workspace.dependencies]` du `Cargo.toml` racine ; remplace `serde`, `clap`, `rmcp`, `schemars` au lieu de les redéclarer ; ne crée rien sous `crates/`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L0b**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Les sept designs de P1 sont `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L0b`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L0b de `docs/design/core.md` : uniquement les sections « Scheduler », « ECS », « Frame », « Settings » et « Scene » de `[workspace.dependencies]` du `Cargo.toml` racine, avec les versions et options du §10 de chaque design, une seule fois chaque clé, sans toucher aux sections de `core-L0`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_base/**`, avec `quanta` pour seule dépendance (Q-D1, `core.md` §3.7 et §14), `TickIndex` et `TrackId` compris. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement `crates/t3dd_math/**`, selon §3.11 et `bench/resultats/P1/prep-maths*.json` ; les méthodes réécrites sont à nous, sans rien de Trillion3D ni d'`ultraviolet`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement `crates/t3dd_alloc/**`, avec l'option `counting` et le test de compilation qui doit échouer (E0521). Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_collections/**`, crate créée entière, manifeste compris. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L5**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L5`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L5 : uniquement `crates/t3dd_journal/**`, crate créée entière, réveil armé compris ; le banc `bench/journal` est à L9. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L6**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L6 : uniquement `crates/t3dd_module/**`, crate créée entière, commandes `module.*`, tests `module_change_waits_for_graphs` et `stopped_module_node_plans_nothing` compris, et ce que `docs/design/reglages.md` §14 demande à `core-L6` (`settings_changed` au nœud S3, copies publiées au `start` et au `stop`). Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L7**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/agents/implementeur.md` et `docs/plan/P1-lots.md` §3.3. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L7 : uniquement `crates/t3dd_engine/**`, et dans `examples/p1-simulation` le manifeste (toutes les dépendances d'emblée), `src/main.rs`, `README.md`, `src/engine_modules.rs`, `tests/alloc_frame.rs`, `tests/alloc_per_task.rs`, et les coquilles vides de la table du §14, auxquelles tu ne touches plus ensuite ; ajoute l'entrée de l'exemple à `members` et rien d'autre dans le `Cargo.toml` racine. La façade crée l'ordonnanceur, attache le conducteur, déclare `EngineCoreSettings` et `CommandCoreSettings`, et fait ce que `docs/design/reglages.md` §14 demande à `core-L7`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L8**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L8`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L8 : uniquement `crates/t3dd_project/**`, crate créée entière ; le branchement dans l'outil `t3dd` est à `commandes-L6`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L9**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L9`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris les bancs `bench/alloc-frame`, `bench/journal`, `bench/maths-enveloppe`, `bench/demarrage` et `bench/pool` (DEC-129 ; fiches selon `docs/gabarits/banc.md`, commandes, sur `bench/shared` sans le modifier) : uniquement ces cinq dossiers. Ne lance aucune mesure : elles se font après la relecture, une à la fois, à la demande de l'agent qui conduit.

**core-LT1 à core-LT7** (une passe par lancement, la précédente fusionnée ; **LT2 ne part qu'une fois tous les lots de bancs préparatoires de P1 fusionnés** ; LT4 ajoute l'entrée `tools/conformity` à `members`, LT2 l'entrée `bench/shared`, chacun la sienne)
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Les designs `docs/design/core.md` et `docs/design/workspace.md` (amendement 1) sont `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-LT<n>`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente la passe LT<n> telle que la décrit `docs/design/workspace.md` §14 et, pour ce que la seconde passe d'amendement y ajoute, `docs/design/workspace.md` §15.17 : uniquement ses fichiers neufs et les fichiers communs qu'elle y nomme, parmi ceux du lot LT de `docs/design/core.md` §14. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

### 5.2 `commandes.md`

**commandes-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_command/**`, manifeste compris, sans dépendance vers `t3dd_settings` ; publie tôt l'interface dont `commandes-L2` a besoin. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement `crates/t3dd_command_macros/**`, sur l'interface publiée de L1. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement `crates/t3dd_link/**`, crate créée entière, réglages `link.*` compris, dans la forme du point d'entrée que les bancs ont retenue. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_mcp/**`, avec le plan B si `prep-commandes-mcp-liste` l'a retenu. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L5**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L5`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L5 : uniquement `crates/t3dd_utcp/**`, sans crate UTCP tierce (DEC-061). Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L6**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L6 : uniquement `crates/t3dd_cli/**` sauf `crates/t3dd_cli/tests/dev_federation.rs`, et `docs/manual/commands.md` ; rends la ligne d'index de `docs/manual/README.md` dans ton message. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L7**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L7 : uniquement `crates/t3dd_cli/tests/dev_federation.rs`, sur les commandes `dev.*` livrées par la passe LT3. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L8**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L8`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L8 : uniquement `examples/p1-simulation/tests/commands_end_to_end.rs`, `examples/p1-simulation/tests/shipped_outputs.rs` et `examples/p1-simulation/scripts/commandes-demo.jsonl`, créés vides par `core-L7` ; une dépendance qui manque à l'exemple se demande à `core-L7`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L9**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L9`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris le banc `bench/commandes-latence` (fiche, commande, sur `bench/shared` sans le modifier) : uniquement ce dossier. Ne lance aucune mesure.

### 5.3 `ordonnanceur.md`

**ordonnanceur-L0**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L0`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L0 : uniquement `crates/t3dd_topology/Cargo.toml` et `crates/t3dd_tasks/Cargo.toml`, avec toutes les dépendances de tous les lots, prises par `workspace = true` ; tu n'écris rien dans le `Cargo.toml` racine. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_topology/src/**` et `crates/t3dd_topology/tests/**`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement les fichiers de `crates/t3dd_tasks` que le §14 lui donne ; crée vides ceux de L3 à L5 sans y écrire. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement `crates/t3dd_tasks/src/graph/**`, `src/wait.rs`, `src/output.rs` et `tests/l3_*.rs` ; les deux tests de l'hôte des modules sont à `core-L6`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_tasks/src/lane.rs`, `src/timer.rs`, `src/job.rs` et `tests/l4_*.rs` ; `JobRunner` implémente le `BackgroundRunner` de `t3dd_command`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L5**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L5`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L5 : uniquement `crates/t3dd_tasks/src/commands.rs`, `src/diagnostics.rs`, `src/probe.rs` et `tests/l5_*.rs`, réglages `task.*` compris. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L6**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris le banc `bench/ordonnanceur` dans le harnais de `bench/prep-ordonnanceur` (partie D), sur `bench/shared` sans le modifier : uniquement ce dossier. Ne lance aucune mesure.

### 5.4 `ecs.md`

**ecs-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_reflect/**` ; publie tôt l'interface dont L2 a besoin. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement `crates/t3dd_reflect_macros/**`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement les fichiers de `crates/t3dd_ecs` que le §14 lui donne ; déclare dans le manifeste toutes les dépendances de la crate, celles de L4 à L8 comprises ; crée les coquilles des lots suivants et n'y écris plus. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_ecs/src/change/**`, `src/query/**` et `tests/l4_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L5**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L5`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L5 : uniquement `crates/t3dd_ecs/src/deferred/**`, `src/resource/**`, `src/event/**` et `tests/l5_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L6**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L6 : uniquement `crates/t3dd_ecs/src/stage/**`, `crates/t3dd_ecs_macros/**` et `crates/t3dd_ecs/tests/l6_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L7**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L7 : uniquement `crates/t3dd_ecs/src/spatial/**` et `tests/l7_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L8**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L8`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L8 : uniquement `crates/t3dd_ecs/src/commands/**`, `src/settings/**`, `tests/l8_*.rs` et `examples/p1-simulation/src/world_demo/**` (coquille de `core-L7`) ; ni le manifeste ni le `main.rs` de l'exemple. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L9**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L9`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris les bancs `bench/ecs-scaling` (C-4, sur les 8 cœurs performance), `bench/ecs-structure`, `bench/ecs-changement`, `bench/ecs-hierarchie`, `bench/reflect`, `bench/macros-expansion`, sur `bench/shared` sans le modifier : uniquement ces six dossiers. Ne lance aucune mesure.

**ecs-L10**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L10`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L10 (DEC-136, `ecs.md` §3.17.2) : uniquement `crates/t3dd_ecs/src/rollback/**` (coquille de L3) et `tests/l10_*.rs` ; tout ton code sous `#[cfg(feature = "rollback")]`, branché sur les points d'accroche de L4 et L5 (`require_log_window`, `RemovedRowSink`, `release_index`) sans modifier leurs fichiers ; la crate doit compiler et passer ses tests avec et sans l'option. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L11**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L11`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris le banc `bench/ecs-instantane` (cibles de `ecs.md` §3.17.2), sur `bench/shared` sans le modifier : uniquement ce dossier. Ne lance aucune mesure.

### 5.5 `frame.md`

**frame-L0**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L0`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L0 : uniquement `crates/t3dd_frame/Cargo.toml` (toutes les dépendances de `frame-L1` à `L6`, dont `rustix` par `workspace = true` sous `cfg(any(target_os = "linux", target_os = "android"))`) et `crates/t3dd_frame/src/lib.rs`, plus les fichiers vides des lots suivants, sans y écrire ensuite. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_frame/src/clock/**`, `src/track/**` et `tests/l1_*.rs`, avec ce que `docs/design/reglages.md` §14 demande à `frame-L1` (entrée « version v » dans la file datée). Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement `crates/t3dd_frame/src/conductor/**`, `src/ring/**`, `src/pacing/**`, `src/clock_source/**` (coquilles de `frame-L0`) et `tests/l2_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement `crates/t3dd_frame/src/step/**`, `src/service/**`, `src/family/**` (coquille de `frame-L0`) et `tests/l3_*.rs`, budget de la frontière lu à la frontière suivante, et ce que `docs/design/reglages.md` §14 demande à `frame-L3` (nœuds S1, S3, `track_born`, étape 1c) ; les deux tests de l'hôte des modules sont à `core-L6`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_frame/src/publish/**`, `src/interp/**`, `src/cadence/**` et `tests/l4_*.rs`, avec la copie des ensembles de réglages à l'extraction que `docs/design/reglages.md` §14 demande. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L5**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L5`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L5 : uniquement `crates/t3dd_frame/src/idle/**` et `tests/l5_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L6**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L6 : uniquement `crates/t3dd_frame/src/commands/**`, `src/settings.rs`, `src/history/**`, `tests/l6_*.rs` et `docs/manual/frame.md`, sans commande qui doublerait `setting.set` ; rends la ligne d'index de `docs/manual/README.md` dans ton message. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L7**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L7 : uniquement `examples/p1-simulation/src/output_stage.rs` (coquille de `core-L7`) et tes fichiers neufs `scripts/frame-replay.jsonl`, `tests/replay.rs`, `tests/frame_transitions.rs` ; les réglages du projet de l'exemple sont à `reglages-L6` : demande-les dans ton message, et passe-les à tes tests par la source « session ». Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L8**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L8`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris les bancs `bench/scene-immobile-cpu` (C-5, avec les scénarios demandés par `core.md`, `commandes.md`, `reglages.md` et `scene.md`) et `bench/frame-pipeline`, sur `bench/shared` sans le modifier : uniquement ces deux dossiers. Ne lance aucune mesure.

**frame-L9**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L9`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L9 (DEC-136, `frame.md` §3.15) : uniquement `crates/t3dd_frame/src/pairing/**`, `src/resim/**`, `src/effects/**` (coquilles de L0), `tests/l9_*.rs` les fichiers neufs `examples/p1-simulation/tests/pairing.rs` et `docs/manual/rewind.md` (en anglais ; rends dans ton message la ligne de l'index `docs/manual/README.md`, que l'agent qui conduit ajoute) ; ni le manifeste ni le `main.rs` de l'exemple ; le code des options sous `#[cfg(feature = "paired-tracks")]` et `#[cfg(feature = "rollback")]`, branché sur les points d'accroche de L1 à L3 et L6 (`TrackRole`, `TrackGroup`, `TrackHook`, `StepVariant`, `BoundaryHook`, `SettingsFanout`) sans modifier leurs fichiers ; la crate doit compiler et passer ses tests sans option, avec chacune, avec les deux. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L10**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L10`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris les bancs `bench/resimulation` (sur une piste rendue `predicting` par `frame.resim.enable`) et `bench/session-solo` (parties « accord », « porte », « pas », « binaire », avec le témoin sans estampille, les marqueurs `#[used]` des options — vérifiés présents dans le build multijoueur avant d'être cherchés absents du build solo — et les symboles témoins sur un build qui garde ses symboles, `frame.md` §12), sur `bench/shared` sans le modifier : uniquement ces deux dossiers. Ne lance aucune mesure.

### 5.6 `reglages.md`

**reglages-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_settings/**` sauf `src/file/**`, `src/commands/**`, `tests/files_*` et `tests/commands_*` (crée vides les deux `mod.rs`) ; le manifeste déclare toutes les dépendances de la crate par `workspace = true`, `t3dd_journal` comprise, sans `t3dd_settings_macros` (L2 en ajoute la ligne et la réexportation) ; tu n'écris rien dans le `Cargo.toml` racine ; `TrackId` est celui de `t3dd_base`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**reglages-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : `crates/t3dd_settings_macros/**`, crate créée entière, manifeste compris, plus, par exception écrite, la seule ligne `t3dd_settings_macros` de `crates/t3dd_settings/Cargo.toml` et la ligne de réexportation de `crates/t3dd_settings/src/lib.rs`, rien d'autre dans `t3dd_settings`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**reglages-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement `crates/t3dd_settings/src/file/**` et `crates/t3dd_settings/tests/files_*` ; une dépendance qui manque au manifeste se demande à L1. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**reglages-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_settings/src/commands/**`, `crates/t3dd_settings/tests/commands_*` et `docs/manual/settings.md` ; C-9 porte ici sur les déclarations présentes ; rends la ligne d'index de `docs/manual/README.md` dans ton message. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**reglages-L6**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L6 : uniquement `examples/p1-simulation/settings/**` (`project.toml` est une coquille de `core-L7`, avec les valeurs que `frame-L7` a demandées ; `settings/platforms/*.toml` neufs), et tes fichiers neufs `examples/p1-simulation/scripts/reglages-demo.jsonl` et `examples/p1-simulation/tests/settings_integration.rs` ; aucun fichier de `t3dd_engine`, `t3dd_module` ni `t3dd_frame`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**reglages-L7**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris le banc `bench/reglages`, sur `bench/shared` sans le modifier : uniquement ce dossier. Ne lance aucune mesure.

### 5.7 `scene.md`

**scene-L0**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L0`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L0 : uniquement `crates/t3dd_scene/Cargo.toml`, `src/lib.rs` et `src/state.rs`, plus les `mod.rs` et `module.rs` vides avec leurs types de champ, que tu ne touches plus ensuite ; le manifeste ne nomme pas `t3dd_module` (`scene-L7` en ajoute la ligne) ; rien dans le `Cargo.toml` racine. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**scene-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_scene/src/format/**`, `src/migrate/**`, `tests/format.rs` et `tests/migrate.rs`, selon les résultats de `bench/prep-scene-formats`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**scene-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement `crates/t3dd_scene/src/document/**`, `src/identity/**`, `src/index/**` et `tests/identity.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**scene-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement `crates/t3dd_scene/src/compose/**` et `tests/compose.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**scene-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_scene/src/project/**`, `src/load/**` et `tests/project.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**scene-L5**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L5`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L5 : uniquement `crates/t3dd_scene/src/edit/**` et `tests/edit.rs` ; la pile d'annulation générique est celle de `t3dd_command`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**scene-L6**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L6 : uniquement `crates/t3dd_scene/src/save/**` et `tests/save.rs` ; toute écriture passe par `replace_files` de `t3dd_command`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**scene-L7**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L7 : uniquement `crates/t3dd_scene/src/commands/**`, `src/settings/**`, `src/module.rs`, `tests/end_to_end.rs`, `docs/manual/scene-format.md`, la seule ligne `t3dd_module` de `crates/t3dd_scene/Cargo.toml` (exception écrite), et dans l'exemple `src/scene_demo/**` et `scenes/**` (coquilles de `core-L7`) ; ni le reste du manifeste de `t3dd_scene` ni le manifeste ou le `main.rs` de l'exemple ; rends la ligne d'index de `docs/manual/README.md` dans ton message. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**scene-L8**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L8`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L8 : uniquement `crates/t3dd_scene/src/diff/**` et `tests/diff.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**scene-L9**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L9`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris le banc `bench/scene-document` et, si les scènes de comparaison de P3 existent, `bench/cmp-scene-files` (sinon, dis-le pour le rapport), sur `bench/shared` sans le modifier : uniquement ces dossiers. Ne lance aucune mesure.

**scene-L10**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L10`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L10 (DEC-143, la fusion à trois voies champ par champ, la commande `scene.merge` et les commandes `scene.conflict.*` dans l'ensemble `merge::commands::SET`, que `scene-L7` inscrit, et la fonction que le pilote `t3dd merge-driver` appelle) : uniquement `crates/t3dd_scene/src/merge/**` (coquille de `scene-L0`) et `tests/merge.rs` ; ni le manifeste de `t3dd_scene` ni ses autres fichiers ; le code de la fusion **se construit sans l'option `engine`** de la crate, et tes tests passent aussi ainsi ; la barre est celle de la partie avant la porte de `bench/prep-scene-fusion`, et son verdict sur ton code (0 conflit sur S1, 0 fusion fausse sur S1 à S4) est ton critère de fin. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

---

## 6. Ce qui coche « P1 terminé »

`P1-coeur.md:378-384`.

| Case | Ce qui la tient | Ce qui manque aujourd'hui |
|------|-----------------|---------------------------|
| Les sept designs portent `Statut : VALIDÉ` | le mainteneur, design par design, après leurs bancs préparatoires (DEC-107) ; et l'amendement de `workspace.md` pour LT | — |
| Une scène s'enregistre, se recharge et redonne le même monde, test à l'appui | `scene-L7` : `save_reload_gives_same_world` (`crates/t3dd_scene/tests/end_to_end.rs`), sur les aller-retour de `scene-L6` et les empreintes de `ecs-L3` ; démontré dans l'exemple (`scene_demo`, `scenes/`) | — |
| C-2 tenu par un test bloquant | `core-L7` : `examples/p1-simulation/tests/alloc_frame.rs` et `tests/alloc_per_task.rs`, dans le workspace donc dans `tools/check.sh`, sur l'allocateur `counting` de `core-L3` et la sonde d'`ordonnanceur-L5` ; contributions : `commandes-L1`, `frame-L2`, `frame-L7` (`tests/frame_transitions.rs`), `ecs-L4`, `L5`, `L7`, `scene-L4`, `L5`, `reglages-L1`, `ordonnanceur-L2` ; `core-L9` publie `bench/alloc-frame` | — |
| C-8 tenu par un test bloquant | `commandes-L6` (trois compositions, parité dans les deux sens), `core-LT3` (étape `command-parity`), `commandes-L7` (`dev.*`), `commandes-L8` (bout en bout) ; parité de chaque domaine : `ordonnanceur-L5`, `ecs-L8`, `frame-L6`, `reglages-L4`, `scene-L7`, `core-L6`, `L7`, `L8` | — |
| C-4 mesuré | `ecs-L9` écrit `bench/ecs-scaling` ; mesuré seul (8 cœurs performance) ; `ordonnanceur-L6` l'éclaire | — |
| C-5 mesuré | `frame-L8` écrit `bench/scene-immobile-cpu`, avec les scénarios de `core`, `commandes`, `reglages`, `scene` ; mesuré seul | — |
| L'exemple tourne sans fenêtre et se pilote par commandes | `core-L7` (l'exemple, son démarrage), `commandes-L8` (`t3dd`, MCP, UTCP ; `commandes-demo.jsonl` rejoué deux fois) ; démonstrations de `ecs-L8`, `frame-L7`, `reglages-L6`, `scene-L7` ; `core-LT6` (`module-presence`) | — |
| `tools/check.sh` et la CI passent ; le rapport est déposé | les sept passes de `core-LT` (dont `hardcoded`, `settings-coverage`, `command-parity`, `module-presence`, CI dans `ci.yml`) ; l'agent qui conduit fusionne `develop` dans `main`, pousse, lit la CI (DEC-089) ; un agent de mesures écrit `docs/rapports/RAPPORT-P1.md` avec les bancs et les reçus de P0 (`P1-coeur.md:48-69`) | réponse du mainteneur à A2 (avant LT4) |

C-9 : `reglages-L4` sur les déclarations présentes, `reglages-L6` sur `p1-simulation`,
`core-LT5` (étape `settings-coverage`).

### À faire trancher avant les premiers lancements

Plus aucun point de découpage ne bloque un lancement. Restent :

1. **Les portes** : les sept designs `VALIDÉ` (DEC-107), `scene.md` compris, qui repasse
   devant le mainteneur avec ses nouveaux bancs (DEC-219) ; et l'amendement 1 de
   `docs/design/workspace.md` pour LT.
2. **La question A2 de `workspace.md`** (section « Licences »), avant `core-LT4`.
3. Fermés par `154fa75`, sans effet sur l'ordre : `core-LT2` attend la fusion de tous les bancs
   préparatoires (point 39, écrit dans `workspace.md` et `core.md`) ; le paragraphe de
   `core.md` n'est plus périmé (point 40) ; LT6 attend `commandes-L6` (point 41).
