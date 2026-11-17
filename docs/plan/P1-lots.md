# P1 — Lots de code : table, ordre, conflits, consignes

> Pour l'agent qui conduit le chantier. Rédigé le 2026-11-17 par un architecte, à partir du
> §14 « Découpage en lots » des sept designs de P1 (tous `SOUMIS`, aucun `VALIDÉ`), de
> `docs/plan/P1-coeur.md`, de `docs/agents/README.md` (« Règles de parallélisme ») et de
> `docs/plan/ETAT.md`. Ce document ne change aucun design : là où un §14 se tait ou se
> contredit, il le dit (§4) et propose une lecture, marquée **proposition**. Une
> proposition qui touche aux fichiers d'un lot demande un amendement du design avant le
> lancement du lot concerné.

Règles qui s'appliquent à tout ce qui suit :

- **DEC-107** : aucun lot d'un design ne part avant que ce design porte `Statut : VALIDÉ`.
  Un lot qui dépend d'un lot d'un autre design attend en plus la fusion de ce lot, donc
  la validation de cet autre design.
- **DEC-106** : jamais plus de cinq sous-agents en même temps — implémenteurs, agents de
  mesures, de conformité, relecteurs compris.
- **DEC-082, DEC-089** : un arbre part du dernier `develop` ; un lot qui ne dépend pas du
  code du précédent n'attend pas sa relecture ; les lots se fusionnent un à un ; seuls la
  liste des membres du workspace et `Cargo.lock` se raccordent à la fusion.
- **DEC-121** : chaque relecture complète se lance dans Claude Code par le mainteneur.
- Les bancs se **mesurent** un à un sur la machine, jamais pendant un autre banc ; ils
  peuvent s'**écrire** en parallèle.
- Les bancs préparatoires de chaque design sont mesurés avant sa validation (DEC-107) :
  les dépendances « réponses de `prep-…` » des §14 sont donc tenues dès qu'un design est
  `VALIDÉ`.

Notation : `core-L3` = lot L3 de `docs/design/core.md`. Les sept préfixes sont `core`,
`commandes`, `ordonnanceur`, `ecs`, `frame`, `reglages`, `scene`. Branche d'un lot :
`lot/P1-<préfixe>-<L#>` (modèle de `docs/agents/README.md`). Dans les colonnes « Dépend
de », un `¹` marque une lecture de ce document là où le design est vague ; le numéro
renvoie au §4.

---

## 1. Table des lots

**60 lots** dans les sept designs : `core` 9 lots de code et le lot d'outillage LT (joué
en trois passes), `commandes` 9, `ordonnanceur` 7, `ecs` 9, `frame` 9, `reglages` 6 (son
L5 n'est pas un lot : c'est une demande à LT), `scene` 10. Six sont des lots de bancs,
écrits par un agent de mesures. S'y ajoutent, **en proposition** : un lot de bancs pour
`core.md` (`core-L9`, §4, point 14) et trois inscriptions faites par l'agent qui conduit
le chantier (I1 à I3).

### 1.1 Inscriptions de l'agent qui conduit le chantier (pas des lots)

| Id | Ce qu'elle fait | Fichier | Quand | Source |
|----|-----------------|---------|-------|--------|
| I1 | section « ECS (P1) » de `[workspace.dependencies]` : `syn` 3.0.10, `quote`, `proc-macro2` ; `serde` sans dérivation seulement si `core-L0` ne l'a pas déjà mise sous cette forme | `Cargo.toml` racine | après `core-L0` et `ordonnanceur-L0`, avant `ecs-L1` | `ecs.md:2961-2966` |
| I2 | ligne `t3dd_settings_macros` de `tools/crates.tsv`, carte régénérée | `tools/crates.tsv`, `docs/architecture/crates.md` | après la validation de `reglages.md` et la fusion de `core-L0`, avant `reglages-L2` ; **sans** `tools/gen-squelette.sh` (proposition, §4 point 1) | `reglages.md:2115-2116` |
| I3 | `toml_parser` 1.1.5 et `toml_writer` 1.2.0 épinglés sur les versions que tire `toml_edit` ; `zmij` et `memchr` selon les règles 4 et 7 du banc | `Cargo.toml` racine | après `reglages-L1` (qui déclare `toml_edit`), avant `scene-L0` | `scene.md:2509-2513` |

### 1.2 `core.md` (§14, `core.md:2618-2648`)

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `core-L0` | inscription des quatre crates neuves et de `t3dd_link` ; sections « Foundation » et « Commands » de `[workspace.dependencies]`, en **remplaçant** les clés déjà présentes (`serde`, `clap`, `schemars`, `rmcp` ; `schemars` retirée si aucune crate ne s'en sert, `ETAT.md:424-427`) | `tools/crates.tsv` (cinq lignes), `docs/architecture/crates.md` (régénéré), sections « Foundation » et « Commands » du `Cargo.toml` racine | `core.md` et `commandes.md` validés¹ ⁽³⁾ ; `lot/P1-toolchain-1-100` fusionné (fait, `51d4770`) | résolution et `cargo-deny` refaits en Rust 1.100 ; `tools/check.sh` passe | contrôles seulement |
| `core-L1` | handles et forme textuelle, `StableId`, `IdSource`, temps, `UtcClock`, erreurs, `EncodedArgs`, `ErrorMessage` ; `TickIndex` et `TrackId`¹ ⁽⁴⁾ | `crates/t3dd_base/**` | `core-L0` | tests du §12 propres à la crate ; aucune dépendance | `crates/t3dd_base/tests/**` |
| `core-L2` | nos types de maths sur glam, séries `wide` (DEC-123), les quatre méthodes réécrites (DEC-122) | `crates/t3dd_math/**` | `core-L0` ; `prep-maths` et sa rotation `wide` mesurés | règles de §3.11 ; exactitude ; enveloppes dans le bruit, vitesse des méthodes réécrites publiée ; aucune dépendance vers `trillion3d-math` | tests de la crate ; banc `bench/maths-enveloppe` **sans propriétaire** (§4 point 14) |
| `core-L3` | allocateur global, `WorkerArena`, `TaskScratch`, `FrameBuffer`, `Pool`, étiquettes, lectures de la machine, pression, option `counting` | `crates/t3dd_alloc/**` | `core-L1` ; `prep-memoire` | tests de §12 ; échec de compilation E0521 ; lectures testées sur la CI des trois systèmes | `crates/t3dd_alloc/tests/**`, doc `compile_fail` |
| `core-L4` | crate `t3dd_collections` entière | `crates/t3dd_collections/**` | `core-L0`, `core-L1`, `core-L3` | tests ; `loom` de `SequencedRing` ; zéro allocation des files | `crates/t3dd_collections/tests/**` |
| `core-L5` | crate `t3dd_journal` entière, réveil au repos | `crates/t3dd_journal/**` | `core-L4` | « journal sans allocation » ; `bench/journal` | test dans la crate ; banc `bench/journal` **sans propriétaire** (§4 point 14) |
| `core-L6` | crate `t3dd_module` entière | `crates/t3dd_module/**` | `core-L1`, `core-L4` ; validés : `ordonnanceur`, `ecs`, `frame`, `commandes`, `reglages` ; « leurs crates livrées », lu ici comme `ordonnanceur-L4`, `ecs-L6`, `frame-L3`, `commandes-L2`, `reglages-L2`¹ ⁽⁵⁾ | ordre (100 lancements), échec, module éteint | `crates/t3dd_module/tests/**` |
| `core-L7` | façade `t3dd_engine` : graine, faits de la machine, commandes du socle, création de l'ordonnanceur et attache du conducteur (`ordonnanceur.md:2631-2633`) ; branchement de `p1-simulation` (allocateur, liste des modules, marque) ; **proposition** : propriétaire de l'exemple (§3.3) | `crates/t3dd_engine/**`, `examples/p1-simulation/src/engine_modules.rs` (généré) ; **proposition** : `examples/p1-simulation/Cargo.toml`, `src/main.rs`, `README.md`, les coquilles des autres lots, les tests C-2 (§3.3) | `core-L5`, `core-L6`, `core-L8` ; `ordonnanceur-L5` (sonde d'allocation, pour C-2 par tâche)¹ ; `frame-L3` | C-2, les deux tests, sur `p1-simulation` ; `project.module.check_presence` ; taille de l'annuaire relevée | `crates/t3dd_engine/tests/**` ; **proposition** : `examples/p1-simulation/tests/alloc_frame.rs`, `alloc_per_task.rs` |
| `core-L8` | crate `t3dd_project` : logique des commandes `project.*` | `crates/t3dd_project/**` | `core-L0`, `core-L1`, `core-L4` (pas l'outil `t3dd` : §4 point 6) | jeu d'essai avec et sans un module, dans les trois sorties ; chaque geste de la fenêtre des modules joué par sa commande | `crates/t3dd_project/tests/**` |
| `core-LT` | outillage : seul lot qui écrit `xtask/**` et `tools/check.sh` ; reçoit les demandes des autres designs (`commandes.md` §13, `reglages-L5`, reports de `ETAT.md`) ; trois passes, jamais deux en même temps | `xtask/**`, `tools/check.sh`, `tools/check-conformite.sh` (hors « Licences »), `crates/t3dd_profiling/**`, `bench/temps-de-build/**`, `docs/manual/workspace-tools.md` ; **à trancher** : `.github/workflows/ci.yml`, `bench/shared/**` (§4 points 15 et 16) | amendement **validé** de `docs/design/workspace.md` (porte à part, hors des sept designs) ; `core-L0` ; passe 1 : `commandes-L2` ; passe 2 : passe 1 et `reglages-L4` ; passe 3 : passe 2, `core-L7`, `core-L8` | contrôles de §12 ; chaque étape demandée dans `tools/check.sh --help` et dans la CI | étapes `command-parity`, `hardcoded`, `settings-coverage`, `project.module.*`, contrôle des features par plateforme ; `dev.build_time.run_series` (portage de `measure.sh`, DEC-100) |
| `core-L9` | **proposition, absent du design** : bancs de `core.md` | `bench/alloc-frame/**`, `bench/journal/**`, `bench/maths-enveloppe/**`, `bench/demarrage/**` | `core-L7` ; `frame-L7` (régime établi de l'exemple) | seuils de §12 publiés | les quatre bancs, par un agent de mesures |

Passes de LT (`core.md:2634-2638`) : **LT1** contrôles de §3.6 (dont `only_in` et le refus
de `trillion3d-math`), contrôle des features propres à une plateforme (DEC-117),
`dev.math_api.check`, `dev.math_usage.measure`, feature `instrumentation-on-demand`,
commandes `dev.*` déclarées avec la macro, `cargo xtask catalog` et `call`,
`dev.build_time.run_series`, étape `command-parity`, reports du contrôle de conformité ;
**LT2** `dev.hardcoded.check`, étapes `hardcoded` (bloquante dès son entrée, DEC-108) et
`settings-coverage` ; **LT3** étape qui lance `t3dd project.module.check` et
`check_presence` sur `p1-simulation`.

### 1.3 `commandes.md` (§14, `commandes.md:2681-2705`)

Son L0 est `core-L0`.

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `commandes-L1` | `t3dd_command` : registre, gel, annuaire de modules, catalogue, porte, enveloppe, codes, schémas, lecteur et écrivain JSON par la réflexion, nœuds de la frontière, files par piste, travaux, événements, relevé des appels, scripts, essai à blanc, `PersistCtx::replace_files` et réserve de copies, historique générique (`UndoEntry`, `StepSink`, `HistoryStore`), `WorldRead`, `WorldAccess`, `SystemSendable`, `SentCommandSink`, `BackgroundRunner` | `crates/t3dd_command/**` | **les six autres designs validés** ; `core-L0`, `core-L1`, `core-L3`, `core-L4` ; `ecs-L1` | tests du registre ; C-2 sur la frontière ; `call_never_panics`, `replay_twice_same_results_and_ids`, `outbound_full_keeps_envelopes`, `tracks_boundaries_share_nothing` | `crates/t3dd_command/tests/**` |
| `commandes-L2` | `t3dd_command_macros` | `crates/t3dd_command_macros/**` | `commandes-L1` (peut partir sur son interface publiée pendant sa relecture) | compilation réussie et refusée ; `names_follow_grammar` | tests de la crate |
| `commandes-L3` | `t3dd_link` : module `link`, point d'entrée, fil `t3dd.link.v1`, client | `crates/t3dd_link/**` | `commandes-L1`, `commandes-L2` ; `core-L6` ; bancs `prep-commandes-*` | `no_link_thread_when_off`, `link_threads_match_form`, `link_rejects_*`, `malformed_wire_never_panics`, `retry_with_same_key_does_not_reapply` | tests de la crate |
| `commandes-L4` | `t3dd_mcp` | `crates/t3dd_mcp/**` | `commandes-L1`, `commandes-L2` | `parity_mcp_schemas`, `mcp_search_mode_under_8k`, intégration en entrée-sortie standard | tests de la crate |
| `commandes-L5` | `t3dd_utcp` : manuel 1.1 | `crates/t3dd_utcp/**` | `commandes-L1`, `commandes-L2` | `utcp_manual_conforms`, `parity_utcp` | tests de la crate |
| `commandes-L6` | `t3dd_cli` : programme `t3dd`, `host.*`, `http.*`, relais, fédération, `confirm`, parité dans les deux sens, `project.*` branchées sur `t3dd_project` | `crates/t3dd_cli/**` sauf `tests/dev_federation.rs` ; `docs/manual/commands.md` | `commandes-L3`, `L4`, `L5` ; `core-L8` | C-8 sur trois compositions ; `parity_terminal_to_catalog`, `http_rejects_*` | tests de la crate |
| `commandes-L7` | parité de l'outillage fédéré | `crates/t3dd_cli/tests/dev_federation.rs` | `commandes-L6` ; `core-LT` passe 1 | `dev.*` dans les trois surfaces et dans la parité | ce fichier |
| `commandes-L8` | tests de bout en bout sur `p1-simulation` : trois surfaces, script rejoué deux fois, deux sorties d'un jeu livré, gestes de la fenêtre des modules | `examples/p1-simulation/tests/commands_end_to_end.rs`, `examples/p1-simulation/tests/shipped_outputs.rs` | `commandes-L1` à `L6` ; `core-L6`, `core-L7`, `core-L8` ; l'exemple | `p1-simulation` piloté entièrement par `t3dd`, MCP, UTCP ; `replay_twice_same_results_and_ids` ; `check_presence` ; quatre tests des sorties | ces deux fichiers |
| `commandes-L9` | banc `bench/commandes-latence` | `bench/commandes-latence/**` | `commandes-L6`, `commandes-L8` | budgets de §6 publiés | banc, agent de mesures |

### 1.4 `ordonnanceur.md` (§14, `ordonnanceur.md:2616-2633`)

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `ordonnanceur-L0` | section « Scheduler » : **exactement** `gdt-cpus`, `objc2`, `objc2-foundation`, `atomic_refcell` ; manifestes des deux crates, toutes leurs dépendances | section « Scheduler » du `Cargo.toml` racine ; `crates/t3dd_topology/Cargo.toml` ; `crates/t3dd_tasks/Cargo.toml` | `ordonnanceur.md` validé ; `core-L0` | `tools/check.sh` et `cargo deny` passent | contrôles |
| `ordonnanceur-L1` | topologie : `read_topology`, `plan_workers`, classes de threads | `crates/t3dd_topology/src/**`, `tests/**` | `ordonnanceur-L0`, `core-L1` ; `prep-ordonnanceur` A, E | règle sur la table de §3.3 et au hasard ; « classe relue » ; relevé de la machine | tests de la crate |
| `ordonnanceur-L2` | noyau d'exécution ; `lib.rs` déclare tous les modules et crée vides les fichiers de L3 à L5 | `crates/t3dd_tasks/src/lib.rs`, `src/queue/**`, `src/participant/**`, `src/sleep.rs`, `src/threads.rs`, `src/fixed.rs`, `src/local.rs`, `src/counters.rs`, `tests/l2_*.rs` | `ordonnanceur-L1` ; `core-L3`, `core-L4`, `core-L5` ; `prep-ordonnanceur` B, C | 8 voleurs, vérificateur de modèle ; aucun réveil perdu ; 0 allocation | `tests/l2_*.rs` |
| `ordonnanceur-L3` | graphe : compilation, liaison, `ModulePresence`, nœuds exclusifs, `BlockOutput`, jalons, installation | `src/graph/**`, `src/wait.rs`, `src/output.rs`, `tests/l3_*.rs` | `ordonnanceur-L2` | tests du graphe ; `absent_node_plans_nothing`, `refused_bind_keeps_absent_nodes_idle` ; E0597, E0382 ; 1 à 256 participants | `tests/l3_*.rs` |
| `ordonnanceur-L4` | voies, minuteurs, `JobRunner` (implémente `BackgroundRunner`), tâches bloquantes | `src/lane.rs`, `src/timer.rs`, `src/job.rs`, `tests/l4_*.rs` | `ordonnanceur-L2` ; `commandes-L1` | voies, minuteurs (0 réveil), travaux annulés | `tests/l4_*.rs` |
| `ordonnanceur-L5` | commandes `task.*`, diagnostics, feature `allocation-probe` | `src/commands.rs`, `src/diagnostics.rs`, `src/probe.rs`, `tests/l5_*.rs` | `ordonnanceur-L3`, `L4` ; `commandes-L1`, `L2` ; `reglages-L1`, `L2`¹ ⁽¹¹⁾ | parité ; la sonde nomme une allocation volontaire | `tests/l5_*.rs` |
| `ordonnanceur-L6` | banc `bench/ordonnanceur` dans le harnais de `prep-ordonnanceur` D | `bench/ordonnanceur/**` | `ordonnanceur-L5` | budgets de §5 publiés ; barre de D comparée | banc, agent de mesures |

### 1.5 `ecs.md` (§14, `ecs.md:2959-3011`)

Avant `ecs-L1` : inscription I1.

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `ecs-L1` | réflexion : descripteurs, `Reflect`, visiteur, `ReflectReader`, `ValueToSerde`, `ReflectSeed` | `crates/t3dd_reflect/**` | `ecs.md` validé ; `core-L1`, `core-L2`, `core-L4` ; I1 | tests de §12 ; aller-retour JSON | tests de la crate |
| `ecs-L2` | `#[derive(Reflect)]` | `crates/t3dd_reflect_macros/**` | `ecs-L1` (pendant sa relecture) | compilation réussie et refusée | tests de la crate |
| `ecs-L3` | monde : `lib.rs` (coquilles des lots suivants), entités, registre, archétypes, magasins, `StorageShare`, `WorldId`, identités, empreintes, observateur de structure | `crates/t3dd_ecs/Cargo.toml`, `src/lib.rs`, `src/entity/**`, `src/registry/**`, `src/storage/**`, `src/identity/**`, `src/fingerprint/**`, `tests/l3_*.rs` | `ecs-L1` ; `core-L3` ; `ordonnanceur-L0` | tests de §12 de L3 ; essai du §10 | `tests/l3_*.rs` |
| `ecs-L4` | versions, `written_in`, journal de structure, requêtes | `src/change/**`, `src/query/**`, `tests/l4_*.rs` | `ecs-L3` ; `ordonnanceur-L3`¹ | rebasage, requêtes, `written_in_*`, `storage_binding_refused_in_step`, `step_refused_while_binding_open` | `tests/l4_*.rs` |
| `ecs-L5` | différé, `CreationBatch`, ressources, `SettingsPublisher` implémenté, événements, `drain_sent_commands` | `src/deferred/**`, `src/resource/**`, `src/event/**`, `tests/l5_*.rs` | `ecs-L4` ; `ordonnanceur-L3` ; `reglages-L1` ; `commandes-L1`¹ ⁽⁷⁾ | `same_world_any_machine` ; modèle naïf ; trois `*_allocates_nothing` ; `log_overflow_keeps_step_readers_exact` | `tests/l5_*.rs` |
| `ecs-L6` | systèmes, accès, nœuds de graphe, `TestWorld`, macros de l'ECS | `src/stage/**`, `crates/t3dd_ecs_macros/**`, `tests/l6_*.rs` | `ecs-L5`, `ecs-L2` ; `ordonnanceur-L3` | accès contrôlés, messages d'erreur, cinq tests de liaison | `tests/l6_*.rs` |
| `ecs-L7` | placement, hiérarchie, propagation | `src/spatial/**`, `tests/l7_*.rs` | `ecs-L6` ; `core-L2` | propagation au bit près ; 2⁴² ; `propagation_allocates_nothing` | `tests/l7_*.rs` |
| `ecs-L8` | commandes de §9, implémentation de `WorldRead` et `WorldAccess`, réglages, démonstration dans l'exemple | `src/commands/**`, `src/settings/**`, `tests/l8_*.rs`, `examples/p1-simulation/src/world_demo/**` | `ecs-L7` ; `commandes-L1`, `L2` ; `reglages-L4`¹ ⁽⁹⁾ ; `core-L7` (l'exemple, §3.3) | C-8, C-9, C-2 sur `p1-simulation` | `tests/l8_*.rs` |
| `ecs-L9` | six bancs | `bench/ecs-scaling/**`, `bench/ecs-structure/**`, `bench/ecs-changement/**`, `bench/ecs-hierarchie/**`, `bench/reflect/**`, `bench/macros-expansion/**` | `ecs-L8` | **C-4 mesuré** ; seuils de §12 | bancs, agent de mesures |

### 1.6 `frame.md` (§14, `frame.md:1877-1896`)

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `frame-L0` | squelette : modules déclarés, fichiers vides, manifeste avec toutes les dépendances | `crates/t3dd_frame/Cargo.toml`, `src/lib.rs` | `frame.md` validé ; `core-L1`, `core-L3`, `core-L4` | `tools/check.sh` passe | — |
| `frame-L1` | temps et pistes | `src/clock/**`, `src/track/**` | `frame-L0` | ancre, rattrapage, abandon, `catchup_follows_rate`, `segment_index_never_grows`, `time_scale_does_not_change_results`, `tracks_grow_without_restart` | tests de la crate (fichiers non nommés par le design, §4 point 21) |
| `frame-L2` | conducteur, attentes, anneau, contre-pression | `src/conductor/**`, `src/ring/**` | `frame-L1` ; `ordonnanceur-L3` | `tracks_run_concurrently`, `output_stall_bounded`, `refused_run_is_retried`, C-2 sur les passages | idem |
| `frame-L3` | gabarit du pas, nœuds 1, 2, 9, 10, graphe et lot de service | `src/step/**`, `src/service/**` | `frame-L2` ; `ecs-L6`¹ ⁽⁸⁾ ; `commandes-L1`¹ ⁽⁸⁾ | `step_order_is_fixed`, `system_commands_order_is_total`, `service_*`, `disabled_module_has_no_node`, `module_change_waits_for_graphs`, `stopped_module_node_plans_nothing` (ces deux-là : §4 point 5) | idem |
| `frame-L4` | publication, interpolation, cadence | `src/publish/**`, `src/interp/**`, `src/cadence/**` | `frame-L0` ; `ecs-L7`¹ ⁽⁸⁾ ; `core-L2` | `interpolation_*`, `publish_copies_only_moved`, `display_sets_follow_toggles` | idem |
| `frame-L5` | sommeil, `WakeAt`, réveil | `src/idle/**` | `frame-L3` ; `ecs-L4` (`written_in`) ; `core-L5` | `skipped_ticks_change_nothing`, `clock_reader_keeps_awake`, `wake_at_wakes_on_tick`, `wake_after_duration_is_cadence_independent`, `equal_wake_at_order_is_fixed` | idem |
| `frame-L6` | commandes, réglages, historique, page de manuel | `src/commands/**`, `src/settings.rs`, `src/history/**`, `docs/manual/frame.md` | `frame-L2` à `L5` ; `commandes-L1`, `L2` ; `reglages-L1`, `L2`¹ | `frame_commands_reachable`, `frame_settings_declared`, `pause_and_run_record_alike` | idem |
| `frame-L7` | piste principale et sortie d'essai dans l'exemple, script, rejeu | `examples/p1-simulation/src/output_stage.rs`, `scripts/frame-replay.jsonl`, `tests/replay.rs` | `frame-L6` ; `core-L7` (façade et exemple) | `replay_is_exact_across_rates` ; `frame_transitions_allocate_nothing` (C-2) | ces fichiers |
| `frame-L8` | bancs | `bench/scene-immobile-cpu/**`, `bench/frame-pipeline/**` | `frame-L7` | **C-5 CPU mesuré** ; seuils de §6 ; rattrapage à 60, 120, 240 Hz | bancs, agent de mesures |

### 1.7 `reglages.md` (§14, `reglages.md:2113-2139`)

Avant `reglages-L2` : inscription I2.

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `reglages-L1` | `t3dd_settings` : déclarations, sources, profils, faits, défauts dérivés, résolution, provenance, versions par piste, `SettingsPublisher`, gel ; crée `src/file/mod.rs` et `src/commands/mod.rs` vides ; manifeste avec **toutes** les dépendances ; lignes de `[workspace.dependencies]` (`toml_edit`…) | `crates/t3dd_settings/**` sauf `src/file/**`, `src/commands/**`, `tests/files_*`, `tests/commands_*` ; lignes ajoutées au `Cargo.toml` racine | **les six autres designs validés** ; `core-L1`, `core-L4` ; `ecs-L1` | résolution, provenance, profils, limites ; `same_inputs_same_result` ; `resolves_on_synthetic_machines` ; `settings_task_allocates_nothing_in_steady_state` | tests de la crate |
| `reglages-L2` | `t3dd_settings_macros` | `crates/t3dd_settings_macros/**` | `reglages-L1` (interface publiée) ; `ecs-L2` ; I2 | compilation réussie et refusée ; `default_exists_once` | tests de la crate |
| `reglages-L3` | fichiers : lecture, écriture qui garde la forme, migration, ligne de commande | `src/file/**`, `tests/files_*` | `reglages-L1` ; `ecs-L1` ; `prep-reglages-formats` | `parse_never_panics`, `reader_error_has_line_and_column`, `edit_keeps_comments_and_order`, `unknown_name_in_file_reported_with_line`, `user_file_migration_reports_kept_renamed_dropped` | `tests/files_*` |
| `reglages-L4` | commandes `setting.*`, `setting.machine.check`, test `settings_coverage`, manuel généré | `src/commands/**`, `tests/commands_*`, `docs/manual/settings.md` | `reglages-L1`, `L2` ; `commandes-L1`, `L2` | C-9 sur `p1-simulation` (§4 point 12) ; `schema_matches_validation` ; deux refus d'écriture par un système | `tests/commands_*` |
| `reglages-L5` | **pas un lot** : demande à `core-LT` passe 2 | — | — | — | — |
| `reglages-L6` | intégration dans la façade, `t3dd_module`, `t3dd_frame` ; fichiers de réglages de l'exemple | « fichiers de `t3dd_engine`, `t3dd_module` et `t3dd_frame` que `core.md` et `frame.md` attribuent à ce lot » (**aucun ne l'est**, §4 point 9) ; `examples/p1-simulation/settings/**` | `reglages-L1` à `L4` ; lots de `core`, `ecs`, `frame`, `ordonnanceur` (lu : `core-L7`, `ecs-L8`, `frame-L6`, `ordonnanceur-L5`)¹ | `declared_default_is_running_value`, `tracks_apply_version_concurrently`, `version_applied_at_recorded_tick_on_replay`, `render_slot_keeps_its_settings`, `no_work_when_nothing_changes` | emplacement des tests non nommé (§4 point 21) |
| `reglages-L7` | banc `bench/reglages` | `bench/reglages/**` | `reglages-L6` | budgets de §6 et §12 publiés | banc, agent de mesures |

### 1.8 `scene.md` (§14, `scene.md:2507-2541`)

Avant `scene-L0` : inscription I3.

| Id | Contenu | Fichiers possédés | Dépend de | Critère de fin | Tests et bancs portés |
|----|---------|-------------------|-----------|----------------|-----------------------|
| `scene-L0` | squelette : manifeste, `lib.rs`, `state.rs`, `mod.rs` et `module.rs` vides avec leurs types de champ | `crates/t3dd_scene/Cargo.toml`, `src/lib.rs`, `src/state.rs` | `scene.md` validé ; `core-L1`, `core-L4` ; `ecs-L1` ; `ecs-L3`¹ ⁽¹⁰⁾ ; I3 | `tools/check.sh` passe | — |
| `scene-L1` | format et migration | `src/format/**`, `src/migrate/**`, `tests/format.rs`, `tests/migrate.rs` | `scene-L0` ; `ecs-L1`, `ecs-L2` ; `prep-scene-formats` | tests « format » et « migration » | ces fichiers |
| `scene-L2` | document, identités, index | `src/document/**`, `src/identity/**`, `src/index/**`, `tests/identity.rs` | `scene-L1` ; `ecs-L3`¹ | « identités », « inconnues », `unknown_field_round_trips`, `returning_module_reads_kept_blocks`, `far_position_round_trips` | `tests/identity.rs` |
| `scene-L3` | compositions | `src/compose/**`, `tests/compose.rs` | `scene-L2` | « compositions », `catalog_grows_past_capacity` | `tests/compose.rs` |
| `scene-L4` | projection et chargement, nœud S4 | `src/project/**`, `src/load/**`, `tests/project.rs` | `scene-L2`, `L3` ; `ecs-L5`¹ ; `ordonnanceur-L4`¹ ; `frame-L3`¹ ; `commandes-L1`¹ | « projection », `replay_two_tracks_same_documents_and_worlds`, `reserve_in_slices_under_budget` ; C-2 au repos | `tests/project.rs` |
| `scene-L5` | éditions et pas d'annulation | `src/edit/**`, `tests/edit.rs` | `scene-L2`, `L4` ; `commandes-L1` | « annulation et clients », `long_edit_is_sliced`, `gesture_edit_allocates_nothing`, `field_edit_allocates_one_step_box`, propriété | `tests/edit.rs` |
| `scene-L6` | enregistrement | `src/save/**`, `tests/save.rs` | `scene-L1`, `L2`, `L4` ; `commandes-L1` | B7 ; aller-retour ; quatre `scene_*` ; `reload_refuses_unsaved_and_clears_history`, `save_as_leaves_original_untouched` | `tests/save.rs` |
| `scene-L7` | commandes, réglages, descripteur de module, scène et démonstration de l'exemple, test de fin, référence du format | `src/commands/**`, `src/settings/**`, `src/module.rs`, `tests/end_to_end.rs`, `examples/p1-simulation/scenes/**`, `examples/p1-simulation/src/scene_demo/**`, `docs/manual/scene-format.md` | `scene-L3` à `L6` ; `reglages-L4`, `commandes-L2`¹ ⁽⁹⁾ ; `core-L6` (descripteur)¹ ; `core-L7` (l'exemple, §3.3) | C-8, C-9, `signals_have_a_channel`, `document_required_when_ambiguous`, **`save_reload_gives_same_world`** | `tests/end_to_end.rs` |
| `scene-L8` | comparaison : `scene.diff`, `scene.projection.diff`, `scene.validate` | `src/diff/**`, `tests/diff.rs` | `scene-L2`, `L3` | tests de diff | `tests/diff.rs` |
| `scene-L9` | bancs | `bench/scene-document/**`, `bench/cmp-scene-files/**` | `scene-L7` | B1 à B8, B10 publiés ; B9, B11 publiés ou reportés | bancs, agent de mesures |

---

## 2. Ordre de lancement

### 2.1 Ce que chaque validation ouvre

Les designs sont validés un à un (DEC-107). Ce qu'une validation permet de lancer dépend
de celles déjà faites :

| Design validé | Lots qu'il ouvre aussitôt (s'il est seul validé, ou avec ceux de la colonne) | Ce qui attend un autre design |
|---------------|------------------------------------------|-------------------------------|
| `core.md` | `core-L1` à `L5`, `core-L8` ; `core-L0` si `commandes.md` l'est aussi (§4 point 3) ; `core-LT` après l'amendement validé de `workspace.md` et `commandes-L2` | `core-L6`, `core-L7` : les cinq autres designs |
| `ordonnanceur.md` (avec `core`) | `ordonnanceur-L0` à `L3` | `L4` : `commandes-L1` ; `L5` : `commandes`, `reglages` |
| `ecs.md` (avec `core`, `ordonnanceur`) | `ecs-L1` à `L4` | `L5` : `reglages-L1`, `commandes-L1` ; `L8` : `reglages`, `commandes`, `core-L7` |
| `frame.md` (avec `core`, `ordonnanceur`) | `frame-L0`, `L1`, `L2` | `L3` : `ecs-L6`, `commandes-L1` ; `L4` : `ecs-L7` |
| `scene.md` (avec `core`, `ecs`) | `scene-L0` (après I3, donc `reglages-L1`), `L1`, `L2`, `L3`, `L8` | `L4` et suivants : `frame`, `commandes`, `ordonnanceur` |
| `commandes.md`, `reglages.md` | `commandes-L1` et `reglages-L1` demandent **les six autres designs validés** (`commandes.md:2694`, `reglages.md:2129`) : ils ne partent qu'avec le septième | — |

**Proposition d'ordre de validation au mainteneur**, pour ne pas laisser d'implémenteur
sans travail : `core.md` et `commandes.md` ensemble (pour `core-L0`), puis
`ordonnanceur.md`, `ecs.md`, `frame.md`, `reglages.md`, et `scene.md` en dernier. Tant que
les sept ne sont pas validés, le chemin critique (§2.3) s'arrête à `commandes-L1`.

### 2.2 Vagues, cinq agents au plus

Calcul fait sur la table du §1 (dépendances `¹` comprises), sept designs validés,
**cinq lots au plus en même temps**, chaque vague ne contenant que des lots dont toutes
les dépendances sont fusionnées à la fin de la vague précédente. Les lots en tête de
chaque vague sont ceux qui ont le plus long chemin derrière eux : ils passent d'abord.
Les relectures, la conformité et les fusions une à une font qu'une vague réelle dure
autant que son lot le plus long ; un lot d'une vague peut partir dès que ses propres
dépendances sont fusionnées, sans attendre la fin de la vague.

| Vague | Lots (≤ 5) | Ce qui la débloque | Remarque |
|:---:|------------|--------------------|----------|
| V1 | `core-L0` | `core.md`, `commandes.md` validés | seul : il écrit le `Cargo.toml` racine ; agent qui conduit ou implémenteur |
| V2 | `core-L1`, `core-L2`, `ordonnanceur-L0` | `core-L0` | `ordonnanceur-L0` touche le `Cargo.toml` racine : aucun autre lot de la vague ne le fait |
| V3 | `core-L3`, `ordonnanceur-L1` | `core-L1` | `core-L2` peut déborder sur V3 et V4 sans rien bloquer avant `ecs-L1` |
| V4 | `core-L4` | `core-L3` | goulet : un seul lot possible |
| — | inscription I1 | `core-L0`, `ordonnanceur-L0` | par l'agent qui conduit |
| V5 | `core-L5`, `ecs-L1`, `frame-L0`, `core-L8` | `core-L4` (et `core-L2` pour `ecs-L1`) | |
| V6 | `ordonnanceur-L2`, `ecs-L3`, `commandes-L1`, `reglages-L1`, `ecs-L2` | `core-L5`, `ecs-L1` | `frame-L1` attend une place ; `reglages-L1` écrit au `Cargo.toml` racine, seul de la vague à le faire |
| — | inscriptions I2, I3 | `reglages.md` validé ; `reglages-L1` | par l'agent qui conduit |
| V7 | `ordonnanceur-L3`, `frame-L1`, `scene-L0`, `commandes-L2`, `ordonnanceur-L4` | `ordonnanceur-L2`, `commandes-L1`, I3 | `reglages-L2`, `reglages-L3` attendent une place |
| V8 | `ecs-L4`, `frame-L2`, `scene-L1`, `reglages-L2`, `commandes-L4` | `ordonnanceur-L3`, `commandes-L2` | `commandes-L5`, `core-LT` (passe 1), `reglages-L3` attendent |
| V9 | `ecs-L5`, `scene-L2`, `ordonnanceur-L5`, `commandes-L5`, `reglages-L4` | `ecs-L4`, `reglages-L2` | |
| V10 | `ecs-L6`, `scene-L3`, `core-LT` passe 1, `reglages-L3`, `ordonnanceur-L6` (écriture du banc) | `ecs-L5` | |
| V11 | `frame-L3`, `ecs-L7`, `core-LT` passe 2, `scene-L8` | `ecs-L6`, `reglages-L4` | |
| V12 | `core-L6`, `frame-L4`, `frame-L5`, `scene-L4` | `frame-L3`, `ecs-L7` | |
| V13 | `commandes-L3`, `core-L7`, `frame-L6`, `scene-L5`, `scene-L6` | `core-L6`, `scene-L4` | `core-L7` crée l'exemple (§3.3) et ajoute le membre du workspace |
| V14 | `commandes-L6`, `ecs-L8`, `frame-L7`, `scene-L7`, `core-LT` passe 3 | `core-L7`, `commandes-L3` | quatre lots écrivent dans `examples/p1-simulation`, chacun ses fichiers |
| V15 | `commandes-L8`, `reglages-L6`, `commandes-L7`, `core-L9`, `ecs-L9` | `commandes-L6`, `ecs-L8`, `frame-L7` | `reglages-L6` bloqué tant que ses fichiers ne sont pas attribués (§4 point 9) |
| V16 | `commandes-L9`, `frame-L8`, `reglages-L7`, `scene-L9` | `commandes-L8`, `frame-L7`, `reglages-L6`, `scene-L7` | bancs : écrits en parallèle, **mesurés un à un** |

Seize vagues au plus court. Les bancs de V10 à V16 s'écrivent en parallèle ; leurs mesures
(une à la fois, machine au repos) viennent après, dans cet ordre : `bench/ordonnanceur`,
`bench/alloc-frame`, `bench/journal`, `bench/maths-enveloppe`, `bench/demarrage`, les six
de l'ECS (C-4 en tête), `bench/scene-immobile-cpu` (C-5), `bench/frame-pipeline`,
`bench/reglages`, `bench/scene-document`, `bench/commandes-latence`, puis les mesures du
rapport (C-1 avec du vrai code, cache partagé, compilateur expérimental).

### 2.3 Ce qui débloque le plus

Chemin critique (le plus long) : `core-L0` → `core-L1` → `core-L3` →
`core-L4` → `core-L5` → `ordonnanceur-L2` → `ordonnanceur-L3` → `ecs-L4` → `ecs-L5` →
`ecs-L6` → `frame-L3` → `core-L6` → `core-L7` → (`ecs-L8`, `frame-L7`, `scene-L7`,
`commandes-L8`, `core-LT` passe 3) → bancs. Tout retard sur ces lots retarde la fin de P1 ;
ils passent en premier dans chaque vague et leur relecture se demande sans attendre.

| Lot | Lots qui en dépendent, directement ou non | Directement | Pourquoi il compte |
|-----|:---:|:---:|--------------------|
| `core-L0` | 62 | 7 | rien ne part sans lui |
| `core-L1` | 59 | 10 | types de base de tout le moteur |
| `core-L3` | 57 | 5 | mémoire : précède collections, journal, ordonnanceur |
| `core-L4` | 56 | 9 | collections : précède `ecs-L1`, `frame-L0`, `commandes-L1`, `reglages-L1` ; seul lot de sa vague |
| `ecs-L1` | 48 | 5 | réflexion : précède `commandes-L1` et `reglages-L1` |
| `commandes-L1` | 36 | **12**, le plus grand nombre | registre, frontière, historique, `BackgroundRunner` : attendu par `ordonnanceur`, `ecs`, `frame`, `reglages`, `scene` |
| `commandes-L2` | 25 | 10 | la macro des commandes, dont dépend toute déclaration de commande |
| `ordonnanceur-L3` | 31 | 5 | graphe et nœuds exclusifs : précède `ecs-L4` à `L6`, `frame-L2` |
| `frame-L3` | 22 | 5 | lot de service : précède `core-L6`, `core-L7`, `scene-L4` |
| `core-L7` | 12 | 7 | la façade et l'exemple : précède tous les lots d'intégration sur `p1-simulation` |

Comptes faits sur les 63 entrées de la table (les trois passes de LT comptées à part,
`core-L9` proposé compris).

---

## 3. Conflits de fichiers

### 3.1 Fichiers à plusieurs écrivains

| Fichier | Écrivains selon les designs | Comment l'éviter |
|---------|------------------------------|------------------|
| `Cargo.toml` racine, `[workspace.dependencies]` | `core-L0` (« Foundation », « Commands »), `ordonnanceur-L0` (« Scheduler »), I1 (« ECS (P1) »), `reglages-L1` (« lignes ajoutées »), I3 (TOML de la scène) | jamais deux écrivains dans le même arbre au même moment : chaque écriture est fusionnée avant que la suivante parte (ordre : `core-L0`, `ordonnanceur-L0`, I1, `reglages-L1`, I3). **Chaque clé a un seul auteur** : `serde`, `clap`, `rmcp`, `schemars` à `core-L0` (qui les remplace) ; `syn`, `quote`, `proc-macro2` à I1, que `reglages-L1` reprend sans les réécrire ; `atomic_refcell`, `loom`, `crossbeam-queue`, `sysctl`, `allocation-counter` comme le dit `ordonnanceur.md:2620`. Une clé écrite deux fois rend le fichier illisible (§4 point 13) |
| `Cargo.toml` racine, `members` | le lot qui crée `examples/p1-simulation` | `members = ["crates/*", "examples/p0-profilage", "xtask"]` (`Cargo.toml:8`) ne prend pas l'exemple : le lot qui le crée l'ajoute ; l'agent qui conduit raccorde à la fusion (DEC-082). Les crates neuves (`t3dd_collections`, `t3dd_journal`, `t3dd_module`, `t3dd_project`, `t3dd_link`, `t3dd_settings_macros`) entrent par le motif `crates/*` |
| `Cargo.lock` | tous | chaque lot committe le sien tel que Cargo l'écrit ; l'agent qui conduit le raccorde à chaque fusion (DEC-082) |
| `tools/crates.tsv`, `docs/architecture/crates.md` | `core-L0` ; I2 (`reglages.md:2115-2116`) | I2 après la fusion de `core-L0`, par l'agent qui conduit, en régénérant la carte seulement (pas `gen-squelette.sh` : la crate naît entière dans `reglages-L2`, comme les autres, `core.md:2640-2642`) |
| `examples/p1-simulation/Cargo.toml`, `src/main.rs` | personne ; `scene-L7` y demande deux lignes (`scene.md:2534`) | proposition du §3.3 |
| `examples/p1-simulation/settings/**` | `reglages-L6` ; `frame-L7` y veut « les réglages du projet » (`frame.md:1892`) | `frame-L7` passe ses valeurs à son test par la source « session » et demande à `reglages-L6` de les écrire au projet (§4 point 17) |
| `examples/p1-simulation/scripts/**` | `frame-L7` (`frame-replay.jsonl`) ; scripts de démonstration de `commandes-L8`, `reglages`, `scene-L7` sans fichier | proposition : un fichier par lot, `scripts/<préfixe>-*.jsonl` (`commandes-demo.jsonl` à `commandes-L8`, `reglages-demo.jsonl` à `reglages-L6`, `scene-demo.jsonl` à `scene-L7`), par amendement des trois designs |
| `crates/t3dd_engine/**`, `crates/t3dd_module/**`, `crates/t3dd_frame/src/**` | `core-L7`, `core-L6`, lots de `frame` ; et `reglages-L6` (« fichiers que `core.md` et `frame.md` attribuent à ce lot ») | aucun fichier n'est attribué : `reglages-L6` ne part pas avant un amendement de `core.md`, `frame.md` et `reglages.md` qui nomme ses fichiers (proposition : `crates/t3dd_engine/src/settings/**`, `crates/t3dd_module/src/settings.rs`, un dossier `crates/t3dd_frame/src/settings_apply/**`, créés en coquilles par `core-L7`, `core-L6` et `frame-L0`, et à lui ensuite) |
| `tools/check.sh`, `xtask/**` | `core-LT` seul ; demandes de `commandes`, `reglages` | les passes de LT ne tournent jamais en parallèle entre elles |
| `.github/workflows/ci.yml` | personne en P1 (le lot 4 de P0 l'a écrit) ; LT doit y faire paraître ses étapes | proposition : à `core-LT`, par amendement de `core.md` §14 (§4 point 15) |
| `bench/shared/**` | personne ; LT « s'appuie sur lui ou l'absorbe » (`ETAT.md:459`) ; tous les bancs s'en servent | proposition : à `core-LT` passe 1 ; les lots de bancs ne le modifient pas, ils le demandent (§4 point 16) |
| `docs/manual/README.md` (table « Pages ») | `commandes-L6`, `reglages-L4`, `frame-L6`, `scene-L7` ajoutent chacun une page ; aucun ne possède l'index | l'implémenteur rend la ligne d'index dans son message ; l'agent qui conduit l'ajoute sur `develop` après la fusion, comme une documentation |
| `bench/README.md` (table « Bancs prévus ») | les lots de bancs | même traitement : l'agent qui conduit le tient à jour après chaque fusion |
| `docs/plan/ETAT.md` | l'agent qui conduit seul | jamais dans un arbre de lot |

Dans une même crate, les §14 règlent eux-mêmes le partage : coquilles créées par un lot
et données au lot suivant (`ordonnanceur-L2`, `ecs-L3`, `frame-L0`, `scene-L0`,
`reglages-L1`), manifeste à un seul lot qui déclare d'emblée toutes les dépendances
(`ordonnanceur-L0`, `frame-L0`, `scene-L0`, `reglages-L1`). `ecs-L3` possède le manifeste
de `t3dd_ecs` mais `ecs.md` ne dit pas qu'il y déclare celles de `L4` à `L8`
(`t3dd_tasks`, `t3dd_command`, `t3dd_settings`) : la consigne de `ecs-L3` le demande
(§4 point 19).

### 3.2 Lots qui ne peuvent pas tourner ensemble

- Tout lot qui écrit au `Cargo.toml` racine (`core-L0`, `ordonnanceur-L0`, `reglages-L1`,
  `core-L7` pour `members`) avec un autre qui y écrit aussi.
- Les trois passes de `core-LT` entre elles.
- Deux lots qui écrivent dans `examples/p1-simulation` n'ont aucun fichier commun dans la
  proposition du §3.3 : ils peuvent tourner ensemble (V14).

### 3.3 Le propriétaire de `examples/p1-simulation` : proposition

**Proposition : `core-L7` (la façade) crée l'exemple et en possède le manifeste, le
`src/main.rs`, le `README.md` et la ligne `members` ; il y crée en coquilles les fichiers
des autres lots, qui leur appartiennent dès sa fusion.**

Concrètement :

1. `core-L7` crée `examples/p1-simulation/Cargo.toml`, `src/main.rs`, `README.md`, et ses
   propres fichiers : `src/engine_modules.rs` (généré), les tests C-2
   (`tests/alloc_frame.rs`, `tests/alloc_per_task.rs`, à inscrire à son lot par amendement).
2. Le manifeste déclare d'emblée toutes les dépendances de l'exemple, dont `t3dd_scene` et
   les modules choisis : la demande de deux lignes de `scene-L7` est servie par
   construction. Une dépendance qui manque s'ajoute par un correctif de `core-L7`, jamais
   par un autre lot (la règle de `reglages.md:2122-2124`).
3. `main.rs` déclare et appelle, avec une signature que fixe la façade, les points
   d'entrée des démonstrations ; `core-L7` crée vides `src/world_demo/mod.rs` (à
   `ecs-L8`), `src/scene_demo/mod.rs` (à `scene-L7`), `src/output_stage.rs` (à
   `frame-L7`), `settings/project.toml` (à `reglages-L6`) et `scenes/` (à `scene-L7`), chacun
   ne contenant qu'un commentaire de module et une fonction d'entrée vide ; il ne les
   touche plus (la règle des coquilles, `ecs.md:3004-3007`, `scene.md:2520-2522`).
4. `ecs-L8`, `frame-L7`, `scene-L7`, `reglages-L6`, `commandes-L8` attendent la fusion de
   `core-L7` (c'est déjà le cas des trois derniers par leurs dépendances ; cela ajoute
   `core-L7` à `ecs-L8` et à `scene-L7`).

D'où vient la réponse :

- `core.md:2629` donne déjà à `core-L7` « le branchement de `p1-simulation` sur
  l'allocateur, la liste des modules et la marque » et le fichier généré de l'exemple ; et
  `core.md:2358-2360` : ce design apporte à l'exemple « l'installation de l'allocateur, la
  liste générée des modules ». Installer l'allocateur global et lancer la liste des
  modules, c'est le rôle de `main.rs` dans un exécutable.
- `ordonnanceur.md:2631-2633` donne à la façade (`core-L7`) la création de l'ordonnanceur
  et l'attache du conducteur : ce que fait le démarrage de l'exemple.
- `P1-coeur.md:16` fait de `core.md` la vue d'ensemble de P1 et le porteur de la façade.
- Le précédent de P0 : le lot qui a livré la crate (`t3dd_profiling`) a aussi créé
  l'exemple `p0-profilage` (`ETAT.md:143-145`).
- `commandes-L8`, `frame-L7` et `reglages-L6` dépendent déjà de la façade
  (`commandes.md:2701`, `frame.md:1892`, `reglages.md:2134`) : aucun ne peut créer
  l'exemple avant elle, et `ecs-L8` comme `scene-L7` ont besoin d'un exemple qui tourne
  pour leurs critères sur `p1-simulation`.

Rejeté : un lot « squelette de l'exemple » posé tôt — son `main.rs` serait réécrit par la
façade, deux propriétaires pour un fichier ; donner l'exemple au premier lot qui le
touche (`frame.md:1892`, `scene.md:2534`) — selon l'ordre, ce serait `ecs-L8`, qui
devrait alors écrire l'assemblage des modules des autres designs, sans la façade.

Coût : `ecs-L8` part deux vagues plus tard (V14 au lieu de V12), hors du chemin critique.

---

## 4. Incohérences entre les §14

Relevées, non corrigées. Les numéros sont ceux des renvois `¹` du §1.

| # | Où | Ce qui ne va pas | Effet sur le lancement |
|---|----|------------------|------------------------|
| 1 | `reglages.md:2115-2116` contre `core.md:2622` et `core.md:2640-2642` | `reglages.md` fait ajouter `t3dd_settings_macros` à `tools/crates.tsv` et « régénérer le squelette et la carte » par l'agent qui conduit ; `core-L0` est le seul propriétaire de ces fichiers (cinq lignes, sans celle-ci), et `core.md` interdit de créer une crate avant son lot (elle naît entière, manifeste compris). `reglages.md:2125` donne pourtant le manifeste de `t3dd_settings_macros` à `L2` | traité par I2 sans `gen-squelette.sh` ; amender l'un des deux designs |
| 2 | `ecs.md:3007` contre `core.md:2640-2641` | `ecs.md` invoque « la même règle que les `lib.rs` vides du lot L0 de `core.md` » ; `core-L0` ne crée aucun fichier sous `crates/` | nom de règle faux ; la règle des coquilles d'`ecs.md` tient seule |
| 3 | `core.md:2622` contre `commandes.md:2683-2686` | `core-L0` dépend du seul « design validé » (`core.md`) mais écrit la section « Commands » avec les versions de `commandes.md` §10 et la ligne `t3dd_link` | `core-L0` attend aussi `commandes.md` validé, ou se fait en deux passes sur les mêmes fichiers |
| 4 | `commandes.md:2694` contre `core.md:2623` | `commandes-L1` attend « `t3dd_base` avec `TrackId` » ; le contenu de `core-L1` ne nomme ni `TrackId` ni `TickIndex`, que `core.md:361` et `core.md:1318` placent pourtant dans `t3dd_base` ; `reglages.md:1195` esquisse un `TrackId` « poignée de piste de `frame.md` » | la consigne de `core-L1` les nomme |
| 5 | `core.md:2628` ; `ordonnanceur.md:2623` ; `frame.md:1888` ; `commandes.md:2696` | `core-L6` attend « les crates livrées » de cinq designs, sans dire quels lots ; lu à la lettre, cela comprend `t3dd_link` (`commandes-L3`), qui attend lui-même `t3dd_module` : boucle. `ordonnanceur.md` place `module_change_waits_for_graphs` et `stopped_module_node_plans_nothing` à `frame-L3` en disant qu'ils demandent « l'hôte des modules » ; `frame-L3` ne dépend pas de `core-L6`, et `t3dd_module` dépend de `t3dd_frame` (`frame.md:1474`, `core.md:152`) : ces tests ne peuvent pas vivre dans `t3dd_frame` sans dépendance de développement en retour | lu : `core-L6` après `ordonnanceur-L4`, `ecs-L6`, `frame-L3`, `commandes-L2`, `reglages-L2` ; les deux tests sont à replacer par amendement (dans `t3dd_module` ou `t3dd_engine`) ; `frame-L3` se termine sans eux |
| 6 | `core.md:2630` contre `commandes.md:2699` | `core-L8` dépend de « l'outil `t3dd` (`commandes.md`) pour s'y brancher » ; `commandes-L6` (l'outil) dépend de `core-L8` et fait lui-même le branchement des `project.*` | boucle ; lu : `core-L8` ne dépend pas de l'outil |
| 7 | `ecs.md:2984` contre `ecs.md:1668`, `commandes.md:2694` | `ecs-L5` livre `drain_sent_commands(&mut dyn SentCommandSink)` et les arguments de commandes envoyés par les systèmes (`SystemSendable`), types de `commandes-L1`, sans dépendre de `commandes-L1` | dépendance ajoutée |
| 8 | `frame.md:1888`, `frame.md:1889` | `frame-L3` dit « `t3dd_ecs` fusionnée (nœuds de systèmes, d'application) » sans lot (lu : `ecs-L6`) et ne dépend pas de `commandes-L1`, alors que son nœud 1 appelle `t3dd_command::apply_surface_writes` (`frame.md:470`) ; `frame-L4` dit « `t3dd_ecs` fusionnée » pour l'interpolation des transformations (lu : `ecs-L7`, le placement) | dépendances ajoutées |
| 9 | `reglages.md:2134` contre `core.md:2628-2629`, `frame.md:1885-1892` | `reglages-L6` possède « les fichiers de `t3dd_engine`, `t3dd_module` et `t3dd_frame` que `core.md` et `frame.md` attribuent à ce lot » : aucun ne lui en attribue ; `crates/t3dd_engine/**` et `crates/t3dd_module/**` sont entiers à `core-L7` et `core-L6`. Par ailleurs `reglages-L6` dépend des « lots de `ecs.md` » et `ecs-L8` dépend de « `reglages.md` livré » (`ecs.md:2987`) : lus tous deux à la lettre, boucle ; même « livré » pour `scene-L7` (`scene.md:2534`, « `reglages.md` et `commandes.md` livrés ») | `reglages-L6` bloqué jusqu'à un amendement ; « livré » lu comme `reglages-L4` et `commandes-L2` |
| 10 | `scene.md:2527`, `scene.md:2529`, `scene.md:2531` | « `t3dd_ecs` (base) » : aucun lot d'`ecs.md` ne s'appelle ainsi (lu : `ecs-L3`) ; « le lot des colonnes détachées et d'`insert_reflected` » (lu : `ecs-L3`) ; « le lot des lots de création » (lu : `ecs-L5`) ; « travaux de fond », « lot de service », « suites internes » sans numéro (lus : `ordonnanceur-L4`, `frame-L3`, `commandes-L1`) | noms à préciser ; aucune boucle |
| 11 | `ordonnanceur.md:2625` ; `frame.md:1891` | « mécanisme de `reglages.md` », « `t3dd_command`, `t3dd_settings` fusionnées » sans numéro | lus : `reglages-L1`, `L2` ; `commandes-L1`, `L2` |
| 12 | `reglages.md:2132` | critère « C-9 sur `p1-simulation` » pour `reglages-L4`, qui ne dépend ni de l'exemple ni de la façade ; il tourne bien avant eux (V9 contre V13) | C-9 sur l'exemple se vérifie à `reglages-L6` ou à `core-LT` passe 2 ; `reglages-L4` se termine sur les déclarations présentes |
| 13 | `ecs.md:2962-2963`, `reglages.md:1637`, `reglages.md:2117`, `commandes.md` §10, `ETAT.md:424-427` | `serde` a trois auteurs possibles (`core-L0` qui la remplace, I1 « sans dérivation s'il n'y est pas déjà », `commandes.md` §10 « sans `derive` ») ; `syn`, `quote`, `proc-macro2` deux (I1 et les « lignes ajoutées » de `reglages-L1`). `core.md:2646` dit les sections des autres designs « à leur L0 », mais `ecs.md` et `scene.md` les font écrire par l'agent qui conduit et `reglages.md` par son L1 | un auteur par clé, §3.1 |
| 14 | `core.md:2624`, `core.md:2627`, `core.md:2284-2305` contre `core.md:2618-2638` | `core.md` §12 annonce `bench/alloc-frame` (« test bloquant + banc », C-2), `bench/journal` (critère de `core-L5`), `bench/maths-enveloppe` (critère de `core-L2`), `bench/demarrage` ; aucun lot de `core.md` ne possède un dossier de `bench/`, et les autres designs renvoient à `bench/alloc-frame (core.md)` (`frame.md:1552`, `ordonnanceur.md:2053`). Les tests C-2 de `core-L7` (« les deux tests sur `p1-simulation` ») n'ont pas de fichier : `core-L7` ne possède de l'exemple que `engine_modules.rs` | `core-L9` proposé ; tests C-2 à `core-L7` par amendement (§3.3). Un banc hors du workspace ne tourne pas dans `tools/check.sh` par défaut : la partie « test bloquant » de C-2 doit vivre dans le workspace |
| 15 | `core.md:2631`, `reglages.md:2133` | LT doit faire paraître chaque étape « dans la CI » sans posséder `.github/workflows/ci.yml`, qui nomme ses étapes une à une ; « la section Licences reste au lot de la CI de P0 » : ce lot est fermé | `ci.yml` et la section « Licences » à donner à LT par amendement |
| 16 | `core.md:2631` contre `ETAT.md:459`, `bench/README.md` | LT « s'appuie sur `bench/shared` ou l'absorbe » sans le posséder ; l'étape `bench` de `tools/check.sh`, écrite avant LT, lui revient | `bench/shared/**` à LT passe 1, figé ensuite |
| 17 | `frame.md:1892` contre `reglages.md:2134` | `frame-L7` porte « les réglages du projet » de l'exemple (`frame.output.rate_hz` à 120, `frame.md:1440`), dont les fichiers sont à `reglages-L6`, qui passe après lui | demande de `frame-L7` à `reglages-L6` |
| 18 | `scene.md:2534`, `frame.md:1892`, `core.md:2629`, `commandes.md:2701`, `ecs.md:2987` | deux formules pour la naissance de l'exemple (« le design qui le porte », « le premier lot de P1 qui le touche ») ; aucun lot ne possède `Cargo.toml` ni `main.rs` de l'exemple ; `P1-coeur.md:212` ne le donne à aucun design | proposition du §3.3 |
| 19 | `ecs.md:2982` | `ecs-L3` possède le manifeste de `t3dd_ecs`, mais rien ne dit qu'il y déclare les dépendances de `L4` à `L8` (`reglages.md:2122-2124` et `ordonnanceur.md:2620` le disent pour les leurs) | demandé dans la consigne de `ecs-L3` |
| 20 | `commandes.md:2087-2094` contre `reglages.md:1796`, `ecs.md:192-193` | `commandes.md` déclare ses réglages (`command.*`, `job.*`, `event.*`, `persist.*`…) « par le mécanisme de `reglages.md` » ; `t3dd_settings` dépend de `t3dd_command`, donc `t3dd_command` ne peut pas s'en servir. Aucun lot de `commandes.md` §14 ne nomme cette déclaration ; seuls les réglages des crates de couche 0 sont rangés dans la façade (`reglages.md:1126`, `reglages.md:1758`) | à trancher par les architectes de `commandes.md` et `reglages.md` avant `commandes-L1` (C-9 en dépend) |
| 21 | `frame.md:1886-1891`, `reglages.md:2134` | `frame-L1` à `L6` ne nomment pas leurs fichiers de tests (les autres designs les rangent par lot, `tests/l<n>_*.rs`) ; `reglages-L6` ne dit pas où vivent ses tests sur `p1-simulation` | proposition : `crates/t3dd_frame/tests/l<n>_*.rs` ; `examples/p1-simulation/tests/settings_integration.rs` à `reglages-L6` |
| 22 | `frame.md:1890` contre `core.md:2627` | `frame-L5` attend le « réveil armé du journal » ; le contenu de `core-L5` dit « réveil au repos » (le §3 de `core.md`, ligne 508, emploie bien « réveil armé ») | mot à aligner, même chose |
| 23 | `core.md:2629` contre `ordonnanceur.md:2631-2633` | `ordonnanceur.md` donne à `core-L7` la création de l'ordonnanceur et l'attache du conducteur ; le contenu de `core-L7` ne les nomme pas | la consigne de `core-L7` les nomme |
| 24 | `ETAT.md:427-428` | « `reglages.md` déclare le fait `os.user_data_dir` » y reste un point ouvert ; il est réglé dans les designs (`reglages.md:473`, `reglages.md:1750`, `core.md:744`) | à retirer d'`ETAT.md` à la prochaine mise à jour |

Aucun lot ne fournit deux fois la même chose : `WorldRead` et `WorldAccess` sont
déclarés par `commandes-L1` et implémentés par `ecs-L8` ; `SettingsPublisher` est
déclaré par `reglages-L1` et implémenté par `ecs-L5` ; `BackgroundRunner` est déclaré par
`commandes-L1` et implémenté par `ordonnanceur-L4`. Les doublons sont de clés de
dépendances (point 13) et de fichiers (points 1, 9, 17).

---

## 5. Consignes de lancement

Modèle : `docs/agents/README.md`, « Implémenter un lot ». Chaque consigne se donne telle
quelle, au modèle `opus` (DEC-084, DEC-120), dans un arbre de travail neuf parti du
dernier `develop`. Les lots de bancs vont à un agent de mesures, `opus` lui aussi parce
qu'il écrit un banc ; il n'en lance pas la mesure. Avant chaque lancement, vérifier que le
design est `VALIDÉ` et que chaque lot de la colonne « Dépend de » est fusionné.

### 5.1 `core.md`

**core-L0**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Les designs `docs/design/core.md` et `docs/design/commandes.md` sont `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L0`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L0 : uniquement `tools/crates.tsv` (les cinq lignes), `docs/architecture/crates.md` (régénéré par `tools/gen-carte-crates.sh`) et les sections « Foundation » et « Commands » de `[workspace.dependencies]` du `Cargo.toml` racine. Remplace `serde`, `clap`, `rmcp` et `schemars` au lieu de les redéclarer, retire `schemars` si aucune crate ne s'en sert ; ne crée rien sous `crates/`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_base/**`, sans aucune dépendance ; `TickIndex` et `TrackId` (§3, §4) en font partie. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement `crates/t3dd_math/**`, selon §3.11 et les résultats de `bench/resultats/P1/prep-maths*.json` ; les méthodes réécrites sont à nous, sans rien de Trillion3D ni d'`ultraviolet`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement `crates/t3dd_alloc/**`, avec l'option `counting` et le test de compilation qui doit échouer (E0521). Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_collections/**`, crate créée entière, manifeste compris. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L5**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L5`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L5 : uniquement `crates/t3dd_journal/**`, crate créée entière ; le banc `bench/journal` n'est pas à toi. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L6**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L6 : uniquement `crates/t3dd_module/**`, crate créée entière, commandes `module.*` comprises. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L7**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/agents/implementeur.md` et `docs/plan/P1-lots.md` §3.3. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L7 : uniquement `crates/t3dd_engine/**` et, dans `examples/p1-simulation`, les fichiers que le §14 amendé te donne (manifeste, `main.rs`, `README.md`, `engine_modules.rs`, tests C-2, coquilles des autres lots) ; la façade crée l'ordonnanceur et attache le conducteur ; ajoute l'exemple à `members` du `Cargo.toml` racine et rien d'autre dans ce fichier. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L8**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L8`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L8 : uniquement `crates/t3dd_project/**`, crate créée entière ; le branchement dans l'outil `t3dd` est à `commandes-L6`, pas à toi. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-LT, passe 1, 2 ou 3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/core.md` est `VALIDÉ`, et l'amendement de `docs/design/workspace.md` aussi. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-LT<n>`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente la passe <n> du lot LT, telle que `docs/plan/P1-lots.md` §1.2 la découpe : uniquement `xtask/**`, `tools/check.sh`, `tools/check-conformite.sh` hors de sa section « Licences », `crates/t3dd_profiling/**`, `bench/temps-de-build/**`, `docs/manual/workspace-tools.md`, et ce que l'amendement t'aura ajouté. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**core-L9 (proposé, après amendement)**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/core.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-core-L9`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris les bancs `bench/alloc-frame`, `bench/journal`, `bench/maths-enveloppe` et `bench/demarrage` (fiches selon `docs/gabarits/banc.md`, commandes, sur `bench/shared`) : uniquement ces quatre dossiers. Ne lance aucune mesure : elles se font après la relecture, une à la fois, à la demande de l'agent qui conduit.

### 5.2 `commandes.md`

**commandes-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_command/**`, manifeste compris ; publie tôt l'interface dont `commandes-L2` a besoin. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement `crates/t3dd_command_macros/**`, sur l'interface publiée de L1. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement `crates/t3dd_link/**`, crate créée entière, dans la forme du point d'entrée que les bancs ont retenue (§3.1.1). Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_mcp/**`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L5**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L5`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L5 : uniquement `crates/t3dd_utcp/**`, sans crate UTCP tierce (DEC-061). Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L6**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L6 : uniquement `crates/t3dd_cli/**` sauf `crates/t3dd_cli/tests/dev_federation.rs`, et `docs/manual/commands.md` ; rends la ligne d'index de `docs/manual/README.md` dans ton message. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L7**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L7 : uniquement `crates/t3dd_cli/tests/dev_federation.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L8**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L8`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L8 : uniquement `examples/p1-simulation/tests/commands_end_to_end.rs`, `examples/p1-simulation/tests/shipped_outputs.rs` et, si le §14 amendé te le donne, `examples/p1-simulation/scripts/commandes-demo.jsonl`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**commandes-L9**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/commandes.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-commandes-L9`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris le banc `bench/commandes-latence` (fiche, commande, sur `bench/shared`) : uniquement ce dossier. Ne lance aucune mesure.

### 5.3 `ordonnanceur.md`

**ordonnanceur-L0**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L0`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L0 : uniquement la section « Scheduler » du `Cargo.toml` racine (exactement les quatre clés du §14), `crates/t3dd_topology/Cargo.toml` et `crates/t3dd_tasks/Cargo.toml`, avec toutes les dépendances des lots suivants. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_topology/src/**` et `crates/t3dd_topology/tests/**`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement les fichiers de `crates/t3dd_tasks` que le §14 lui donne, et crée vides ceux de L3 à L5 sans y écrire. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement `crates/t3dd_tasks/src/graph/**`, `src/wait.rs`, `src/output.rs` et `tests/l3_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_tasks/src/lane.rs`, `src/timer.rs`, `src/job.rs` et `tests/l4_*.rs` ; `JobRunner` implémente le `BackgroundRunner` de `t3dd_command`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L5**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L5`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L5 : uniquement `crates/t3dd_tasks/src/commands.rs`, `src/diagnostics.rs`, `src/probe.rs` et `tests/l5_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ordonnanceur-L6**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/ordonnanceur.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ordonnanceur-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris le banc `bench/ordonnanceur` dans le harnais de `bench/prep-ordonnanceur` (partie D), sur `bench/shared` : uniquement ce dossier. Ne lance aucune mesure.

### 5.4 `ecs.md`

**ecs-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_reflect/**` ; publie tôt l'interface dont L2 a besoin. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement `crates/t3dd_reflect_macros/**`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement les fichiers de `crates/t3dd_ecs` que le §14 lui donne ; crée les coquilles des lots L4 à L8 sans y écrire ensuite ; déclare dans le manifeste les dépendances de tous les lots de la crate (`t3dd_tasks`, `t3dd_command`, `t3dd_settings` compris). Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_ecs/src/change/**`, `src/query/**` et `tests/l4_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L5**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L5`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L5 : uniquement `crates/t3dd_ecs/src/deferred/**`, `src/resource/**`, `src/event/**` et `tests/l5_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L6**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L6 : uniquement `crates/t3dd_ecs/src/stage/**`, `crates/t3dd_ecs_macros/**` et `crates/t3dd_ecs/tests/l6_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L7**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L7 : uniquement `crates/t3dd_ecs/src/spatial/**` et `tests/l7_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L8**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L8`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L8 : uniquement `crates/t3dd_ecs/src/commands/**`, `src/settings/**`, `tests/l8_*.rs` et `examples/p1-simulation/src/world_demo/**` ; ni le manifeste ni le `main.rs` de l'exemple. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**ecs-L9**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/ecs.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-ecs-L9`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris les bancs `bench/ecs-scaling` (C-4, sur les 8 cœurs performance), `bench/ecs-structure`, `bench/ecs-changement`, `bench/ecs-hierarchie`, `bench/reflect`, `bench/macros-expansion`, sur `bench/shared` : uniquement ces six dossiers. Ne lance aucune mesure.

### 5.5 `frame.md`

**frame-L0**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L0`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L0 : uniquement `crates/t3dd_frame/Cargo.toml` (toutes les dépendances de la crate) et `crates/t3dd_frame/src/lib.rs`, plus les fichiers vides des lots suivants, sans y écrire ensuite. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_frame/src/clock/**`, `src/track/**` et `tests/l1_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement `crates/t3dd_frame/src/conductor/**`, `src/ring/**` et `tests/l2_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement `crates/t3dd_frame/src/step/**`, `src/service/**` et `tests/l3_*.rs` ; les deux tests qui demandent l'hôte des modules ne sont pas à toi tant que le design ne les a pas replacés (`docs/plan/P1-lots.md` §4, point 5). Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_frame/src/publish/**`, `src/interp/**`, `src/cadence/**` et `tests/l4_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L5**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L5`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L5 : uniquement `crates/t3dd_frame/src/idle/**` et `tests/l5_*.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L6**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L6 : uniquement `crates/t3dd_frame/src/commands/**`, `src/settings.rs`, `src/history/**`, `tests/l6_*.rs` et `docs/manual/frame.md` ; rends la ligne d'index de `docs/manual/README.md` dans ton message. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L7**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L7 : uniquement `examples/p1-simulation/src/output_stage.rs`, `examples/p1-simulation/scripts/frame-replay.jsonl` et `examples/p1-simulation/tests/replay.rs` ; les réglages du projet de l'exemple sont à `reglages-L6` : demande-les, passe-les à ton test par la source « session ». Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**frame-L8**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/frame.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-frame-L8`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris les bancs `bench/scene-immobile-cpu` (C-5, avec les scénarios demandés par `core.md`, `commandes.md`, `reglages.md` et `scene.md`) et `bench/frame-pipeline`, sur `bench/shared` : uniquement ces deux dossiers. Ne lance aucune mesure.

### 5.6 `reglages.md`

**reglages-L1**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L1`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L1 : uniquement `crates/t3dd_settings/**` sauf `src/file/**`, `src/commands/**`, `tests/files_*` et `tests/commands_*` (crée vides les deux `mod.rs`), et les lignes de ce design dans `[workspace.dependencies]`, sans redéclarer une clé déjà présente (`syn`, `quote`, `proc-macro2`, `serde`). Le manifeste déclare toutes les dépendances de la crate. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**reglages-L2**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L2`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L2 : uniquement `crates/t3dd_settings_macros/**`, crate créée entière, manifeste compris. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**reglages-L3**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L3`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L3 : uniquement `crates/t3dd_settings/src/file/**` et `crates/t3dd_settings/tests/files_*` ; si une dépendance manque au manifeste, demande-la à L1. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**reglages-L4**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L4`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L4 : uniquement `crates/t3dd_settings/src/commands/**`, `crates/t3dd_settings/tests/commands_*` et `docs/manual/settings.md` ; rends la ligne d'index de `docs/manual/README.md` dans ton message. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**reglages-L6 (après l'amendement qui nomme ses fichiers)**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L6`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L6 : uniquement les fichiers de `t3dd_engine`, `t3dd_module` et `t3dd_frame` que les designs amendés te donnent, et `examples/p1-simulation/settings/**`, avec les valeurs que `frame-L7` a demandées. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**reglages-L7**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/reglages.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-reglages-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris le banc `bench/reglages`, sur `bench/shared` : uniquement ce dossier. Ne lance aucune mesure.

### 5.7 `scene.md`

**scene-L0**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L0`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L0 : uniquement `crates/t3dd_scene/Cargo.toml`, `src/lib.rs` et `src/state.rs`, plus les `mod.rs` et `module.rs` vides avec leurs types de champ, que tu ne touches plus ensuite. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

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
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L7`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L7 : uniquement `crates/t3dd_scene/src/commands/**`, `src/settings/**`, `src/module.rs`, `tests/end_to_end.rs`, `examples/p1-simulation/scenes/**`, `examples/p1-simulation/src/scene_demo/**` et `docs/manual/scene-format.md` ; ni le manifeste ni le `main.rs` de l'exemple ; rends la ligne d'index de `docs/manual/README.md` dans ton message. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**scene-L8**
> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et `docs/agents/implementeur.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L8`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Implémente le lot L8 : uniquement `crates/t3dd_scene/src/diff/**` et `tests/diff.rs`. Tu peux lire le source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

**scene-L9**
> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`, `docs/plan/P1-coeur.md`, `docs/agents/mesures.md` et `bench/README.md`. Le design `docs/design/scene.md` est `VALIDÉ`. Tu travailles dans ton arbre de travail git, sur la branche `lot/P1-scene-L9`, et tu y committes ; ni sur `develop` ni sur `main`, aucun push. Écris le banc `bench/scene-document` et, si les scènes de comparaison de P3 existent, `bench/cmp-scene-files` (sinon, dis-le pour le rapport), sur `bench/shared` : uniquement ces dossiers. Ne lance aucune mesure.

---

## 6. Ce qui coche « P1 terminé »

`P1-coeur.md:358-364`.

| Case | Ce qui la tient | Ce qui manque aujourd'hui |
|------|-----------------|---------------------------|
| Les sept designs portent `Statut : VALIDÉ` | le mainteneur, design par design, après leurs bancs préparatoires (DEC-107) ; aucun lot | — |
| Une scène s'enregistre, se recharge et redonne le même monde, test à l'appui | `scene-L7` : `save_reload_gives_same_world` (`crates/t3dd_scene/tests/end_to_end.rs`), appuyé sur les aller-retour de `scene-L6` (`tests/save.rs`) et sur les empreintes de `ecs-L3` ; démonstré par le script de l'exemple (`scene-L7`) | le script n'a pas de fichier (§3.1) |
| C-2 tenu par un test bloquant | `core-L7` : les deux tests C-2 sur `p1-simulation` (fenêtre globale, par tâche), sur l'allocateur de comptage de `core-L3` et la sonde `allocation-probe` d'`ordonnanceur-L5` ; contributions bloquantes : `commandes-L1` (frontière), `frame-L2` et `frame-L7` (`frame_transitions_allocate_nothing`), `ecs-L5` et `ecs-L7` (`*_allocates_nothing`), `scene-L4` et `scene-L5`, `reglages-L1`, `ordonnanceur-L2` ; le banc `bench/alloc-frame` publie les services (`core-L9`, proposé) | fichiers des tests C-2 et lot du banc (§4 point 14) ; le test doit vivre dans le workspace pour bloquer `tools/check.sh` |
| C-8 tenu par un test bloquant | `commandes-L6` (C-8 sur trois compositions, parité dans les deux sens), `core-LT` passe 1 (étape `command-parity`), `commandes-L7` (`dev.*`), `commandes-L8` (bout en bout sur l'exemple) ; parité de chaque domaine : `ordonnanceur-L5`, `ecs-L8`, `frame-L6`, `reglages-L4`, `scene-L7`, `core-L6`, `core-L7`, `core-L8` | — |
| C-4 mesuré | `ecs-L9` écrit `bench/ecs-scaling` ; un agent de mesures le lance seul sur la machine (8 cœurs performance) ; `ordonnanceur-L6` (`bench/ordonnanceur`) l'éclaire | — |
| C-5 mesuré | `frame-L8` écrit `bench/scene-immobile-cpu`, avec les scénarios de `core.md` (réveils au repos), `commandes.md` (avec et sans `link`), `reglages.md` (`no_work_when_nothing_changes`) et `scene.md` (« scène ouverte ») ; mesuré seul | — |
| L'exemple tourne sans fenêtre et se pilote par commandes | `core-L7` (l'exemple et son démarrage, §3.3), `commandes-L8` (`p1-simulation` piloté entièrement par `t3dd`, MCP, UTCP ; script rejoué deux fois), avec les démonstrations de `ecs-L8`, `frame-L7`, `reglages-L6`, `scene-L7` ; `core-LT` passe 3 (`check_presence` dans `tools/check.sh`) | propriétaire de l'exemple (§3.3) ; fichiers de `reglages-L6` (§4 point 9) |
| `tools/check.sh` et la CI passent ; le rapport est déposé | toutes les passes de `core-LT` fusionnées (étapes `hardcoded` bloquante, `settings-coverage` pour C-9, `command-parity`, `project.module.*`) ; l'agent qui conduit fusionne `develop` dans `main`, pousse, lit la CI (DEC-089) ; un agent de mesures écrit `docs/rapports/RAPPORT-P1.md` avec les bancs ci-dessus et les « reçus de P0 » (`P1-coeur.md:33-49` : C-1 refait avec du vrai code par `dev.build_time.run_series`, cache de build partagé, compilateur expérimental, charge qui relie `p1-simulation`) | `.github/workflows/ci.yml` sans propriétaire (§4 point 15) |

C-9, critère du brief sans case propre, est tenu par `reglages-L4` (`settings_coverage`)
et par `core-LT` passe 2 (étape `settings-coverage`), sur l'exemple une fois `core-L7` et
`reglages-L6` fusionnés (§4 point 12).

### À faire trancher avant les premiers lancements

Dans l'ordre où ils bloquent :

1. `core-L0` attend-il `commandes.md` validé, ou part-il en deux passes (§4 point 3) ?
2. L'amendement de `docs/design/workspace.md` (porte de `core-LT`, hors des sept designs).
3. Les réglages de `commandes.md` et leur crate (§4 point 20), avant `commandes-L1`.
4. Les lots exacts derrière « crates livrées » de `core-L6` et la place des deux tests de
   l'hôte des modules (§4 point 5), avant `frame-L3`.
5. Le propriétaire de l'exemple (§3.3) et les fichiers C-2 et `core-L9` (§4 point 14),
   avant `core-L7`.
6. Les fichiers de `reglages-L6` (§4 point 9) ; `ci.yml` et `bench/shared` à LT (§4
   points 15 et 16).
