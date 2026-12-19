# mires — 14. Découpage en lots
Index : [mires](001-mires-sommaire-et-validation.md)

## 14. Découpage en lots

**Ce qui existe au 2026-12-19** (lu dans le dépôt). La crate `t3dd_test_scenes` **n'existe pas**. Les
comptes que `mires-L1a` lit existent : `Conductor::status` et `Conductor::tracks`
(`crates/t3dd_frame/src/conductor/cycle.rs`, avec `track_steps`, `steps_slept`, `output_images`) ;
`Scheduler::counter` (`crates/t3dd_tasks/src/participant/scheduler.rs`) ; l'allocateur qui compte
(`t3dd_alloc`, option `counting`) ; `cpu.levels` (`t3dd_topology`) ; `QueryState::plan`
(`crates/t3dd_ecs/src/query/state.rs`), `for_each_changed` (`query/walk.rs`), `write_all` (`query/write.rs`) ;
`WakeAt` (`crates/t3dd_frame/src/idle/mod.rs`). Les statistiques de nœud de l'ECS **n'existent pas**.
`present.latency.read` **n'existe pas** (lot `presentation-L3`). La façade (`core-L7b`), le lien
(`commandes-L3`), `gpu-L3`, `gpu-L6`, `metal-L1`, `exemple-L1` et `presentation-L1` sont fusionnés.

Chaque lot ci-dessous dit : ce qu'il livre, les fichiers qu'il possède, ses essais (§12), ce qu'il attend,
et quand il est fini. Un lot qui attend une **exigence** d'une autre spec (fichier 009) ne fusionne pas avant
qu'elle soit tenue. Tout lot passe `tools/check.sh`, la relecture complète et la conformité (DEC-078).

### `mires-L1a` — le contrat et le cœur, sur ce qui existe

- **Livre** : la crate `t3dd_test_scenes` (couche 5, outil ; sa ligne de `tools/crates.tsv` est écrite par
  l'agent qui conduit) ; le contrat (§3.2), **champ `concerns` compris** ; le constructeur de monde, qui prend
  le décalage d'origine (`test_scenes.origin_offset_m`) ; la déclaration des réglages `test_scenes.*` et de
  leurs défauts (inscrits au registre par `mires-L3`), **description élargie de `test_scenes.batch.max`
  comprise** ; les lois (§3.4.2) ; `idle-core` et `scale-core` sur les comptes qui existent, en essais
  d'intégration sur `t3dd_ecs`, `t3dd_tasks`, `t3dd_frame` et `t3dd_alloc`, sans façade ni module.
- **Comptes lus** : ceux de la liste ci-dessus ; les lignes reçues, comptées par le lecteur de la mire ; les
  voies de publication (`t3dd_frame::publish`) si elles se lisent d'une autre crate. Le lot le vérifie à son
  ouverture ; sinon ce compte passe à `mires-L1b` avec l'exigence E-FRM-1.
- **Fichiers** : `crates/t3dd_test_scenes/{Cargo.toml,src/lib.rs,src/contract.rs,src/builder.rs,src/laws.rs,src/settings.rs,src/core_scenes/{mod.rs,idle.rs,scale.rs}}`,
  `crates/t3dd_test_scenes/tests/core_scenes.rs`.
- **Essais** : `scene_world_is_a_pure_function_of_seed_and_load`, `motion_is_a_pure_function_of_sim_time`,
  `idle_core_proof`, `idle_core_red_under_idle_writer`, `idle_core_red_under_idle_timer`,
  `idle_core_ends_on_its_dated_step`, `scale_core_proof`, `scale_core_red_under_scan_all`,
  `scale_core_rows_do_not_change_with_workers`, `law_bounded_by_content_reads_b_at_rest_and_a_on_the_smallest_content`,
  `law_needs_two_contents_to_judge`, `law_independent_of_size_holds_exactly`,
  `a_proof_that_read_nothing_fails_by_name`, `test_scene_systems_allocate_nothing`,
  `every_scene_names_what_it_concerns`.
- **Attend** : la validation de cette spec ; rien d'autre (`t3dd_ecs`, `t3dd_tasks`, `t3dd_frame`,
  `t3dd_alloc`, `t3dd_settings`, `t3dd_topology` sont fusionnées).
- **Fini quand** : ses essais sont verts, chacun vu rouge sous son mutant ; `tools/check.sh` passe.

### `mires-L1b` — ce que le monde a lu

- **Livre** : les comptes par système d'`idle-core` et de `scale-core` ; la preuve « aucune ligne lue dans un
  bloc inchangé » ; les lignes publiées si `mires-L1a` n'a pas pu les lire.
- **Fichiers** : `crates/t3dd_test_scenes/src/core_scenes/node_counts.rs`,
  `crates/t3dd_test_scenes/tests/core_scenes_nodes.rs` ; la ligne `mod node_counts` de
  `src/core_scenes/mod.rs` (accordée à ce lot).
- **Essais** : `scale_core_reads_no_row_in_an_unchanged_block`, `idle_core_runs_no_system`, rouges sous
  `scan_all` et `idle_writer`.
- **Attend** : `mires-L1a` ; **E-ECS-1** (bloquante : les statistiques de nœud et leur lot) ; E-FRM-1 s'il le
  faut.
- **Fini quand** : ses essais sont verts et vus rouges sous leurs mutants.

### `mires-L2` — les mesures d'image

- **Livre** : FLIP en Rust d'après les articles ; le résidu de traînée ; la mémoire d'une découverte ; la part
  qui scintille ; le saut d'un niveau ; l'ancre ; la comparaison de recensements ; les valeurs gardées de
  l'outil d'origine (`tests/data/flip_reference.ron`).
- **Piste à trancher dans ce lot (la part qui scintille)** : comparer chaque image non seulement à la
  précédente, mais aussi à celles d'**un, deux et trois pas plus tôt**, pour voir un scintillement à
  plusieurs fréquences (Yang, Ji, Zhu, Yang et Jin, « No-Reference Rendered Video Quality Assessment: Dataset
  and Metrics », arXiv 2510.13349, 2025-10-15 : différences entre images voisines et entre images séparées
  d'un, deux et trois intervalles). Le lot écrit l'essai
  `flicker_share_sees_a_slow_blink_that_one_gap_misses` (un pixel qui change lentement sur quatre images :
  l'écart d'une image reste sous le seuil, l'écart de trois le passe). Si l'essai montre le gain, le lot
  prend les écarts par le réglage `test_scenes.flicker.frame_gaps` (défaut 1, 2, 3 ; §9) ; sinon il garde
  l'écart d'une image et l'écrit dans cette spec.
- **Fichiers** : `crates/t3dd_test_scenes/src/measure/**`, `crates/t3dd_test_scenes/tests/measure.rs`,
  `crates/t3dd_test_scenes/tests/data/**`, `crates/t3dd_test_scenes/licenses/**` (seulement si un morceau
  du code de référence est repris, §10) ; la ligne `pub mod measure` de `src/lib.rs` (accordée à ce lot).
- **Essais** : `flip_matches_the_reference_values`, `trail_residual_sees_a_painted_trail`,
  `discovery_memory_sees_a_slow_fade`, `flicker_share_counts_a_blinking_pixel`,
  `flicker_share_sees_a_slow_blink_that_one_gap_misses`, `detail_jump_ignores_pure_motion`,
  `anchor_stops_a_changed_subject`, `census_change_stops_the_run`.
- **Attend** : `mires-L1a` ; la recherche des brevets de FLIP dans les bases de brevets (§10), écrite par un
  agent de recherche avant le départ du lot ; la lecture des licences de ce que tire l'outil d'origine pour
  refaire l'étalon (§10).
- **Fini quand** : ses essais sont verts en CI, sans l'outil d'origine.

### `mires-L3` — le module, l'hôte, la série, le contrôle

- **Livre** : le module `test_scenes` (commandes du §9, inscription des réglages, résultats, seuils écrits,
  abaissés et relevés, plancher A/A, bruit lu dans `bench/shared`) ; `test_scenes.batch.run` et ses
  processus neufs ; le programme `t3dd-test-scenes` sans fenêtre ; **pour le calibreur** (§3.14.5) :
  l'argument `mutant?` de `test_scenes.show`, la requête `test_scenes.readings`, les options `--show` et
  `--mutant` de l'hôte, l'arrêt de l'hôte quand le lien de l'éditeur se ferme, `concerns` rendu par `list`
  et `describe` ; la partie loin de l'origine en comptes ; la mesure de la mémoire d'un enfant et le défaut
  revu de `test_scenes.batch.max` ; le manuel ; l'étape `mires` de `tools/check.sh` et son passage en CI.
- **Fichiers** : `crates/t3dd_test_scenes/src/{module.rs,commands/**,results.rs,thresholds.rs,catalogue.rs,batch.rs}`,
  `crates/t3dd_test_scenes/src/bin/t3dd-test-scenes.rs`, `crates/t3dd_test_scenes/thresholds/` (le dossier ;
  les seuils d'une mire appartiennent au lot qui l'ajoute), `crates/t3dd_test_scenes/tests/module.rs`,
  `docs/help/en/tools/test-scenes.md`. Accordées à ce lot : la ligne du manuel dans `docs/help/en/README.md` ;
  ses lignes de `Cargo.toml` (`t3dd_engine`, `t3dd_command`, `t3dd_link`, `bench-runner`, `serde_json`, la
  clé `default-only-in` du module, le binaire) et de `src/lib.rs` (ses modules) ; les lignes de l'étape
  `mires` dans `tools/check.sh` et `.github/workflows/ci.yml` ; la commande `dev.test_scenes.check` dans
  `xtask` (E-WS-1).
- **Essais** : `every_scene_turns_red_under_its_mutant`, `tighten_never_raises`,
  `threshold_write_refuses_an_existing_file`, `threshold_write_needs_red_mutants`,
  `threshold_raise_needs_a_decision`, `threshold_margin_is_the_measured_noise`, `quality_auto_is_refused`,
  `test_scenes_off_costs_nothing`, `test_scenes_absent_from_a_production_output`,
  `a_crashed_scene_is_named_and_the_batch_goes_on`, `batch_stops_at_the_first_red`,
  `origin_offset_keeps_the_counts`, `result_clear_keeps_a_copy_and_restores_by_group`,
  `a_scene_writes_at_its_stable_path`, `every_concerned_domain_is_one_the_registry_declares`,
  `show_with_a_mutant_shows_the_defect_and_never_judges`, `readings_cost_nothing_when_nobody_reads`,
  `a_setting_set_on_a_showing_host_reaches_the_scene_at_its_boundary`,
  `show_from_the_command_line_opens_the_named_scene`, `a_shown_scene_stops_when_its_link_closes`,
  `too_many_shown_is_refused_by_name`.
- **Attend** : `mires-L1a` ; `core-L7b` (fusionné) ; **E-CORE-1**, **E-WS-1**, **E-WS-2** (bloquantes).
- **Fini quand** : ses essais sont verts ; parité C-8 et couverture C-9 tenues ; l'étape `mires` passe.

### `mires-L4` — le banc

- **Livre** : `bench/mires`, un lanceur de `test_scenes.batch.run` sur la machine de mesure (verrou, première
  ligne, JSON) ; `idle-core` et `scale-core` en temps réel (réveils, temps, exposants) ; sa fiche.
- **Fichiers** : `bench/mires/**` ; la ligne `mires` des « Bancs prévus » de `bench/README.md` (accordée).
- **Essais** : le banc lancé ; son JSON versé ; la fiche selon `docs/regles/gabarits/banc.md`.
- **Attend** : `mires-L3`.
- **Fini quand** : le banc a tourné sur la machine de mesure et sa fiche est écrite.

### `mires-L5` — le repos de la fenêtre, en comptes

- **Livre** : `idle-host` en comptes : images, images rendues et présentées ; les soumissions et les réveils
  des fils de veille et de présentation **s'ils existent à l'ouverture du lot** (E-GPU-1, E-PRS-5 ; sinon au
  banc, `mires-L6`, et dans la preuve en comptes au premier lot de mire qui suit leur fusion) ; l'hôte
  `t3dd-test-scenes` avec sa fenêtre (`--show` dans sa fenêtre).
- **Fichiers** : `crates/t3dd_test_scenes/src/host_scenes/{mod.rs,idle.rs}`,
  `crates/t3dd_test_scenes/tests/host_scenes_idle.rs`. Accordées : la ligne `mod host_scenes` de
  `src/lib.rs` ; ses lignes de `Cargo.toml` (`t3dd_gpu`, `t3dd_present`, `t3dd_input`) ; les lignes du
  programme qui ouvrent l'hôte fenêtré ; sa ligne de `src/catalogue.rs` ; `thresholds/idle-host/**` hors
  du régime chronométré.
- **Essais** : `idle_host_proof`, `idle_host_red_under_redraw_always`.
- **Attend** : `mires-L3` ; `exemple-L1` (fusionné) ; la porte de P1, comme tout code de P2 hors du chemin
  de la première fenêtre (DEC-258).
- **Fini quand** : `idle_host_proof` vert, rouge sous `redraw_always`.

### `mires-L6` — la cadence en plein écran, et le repos chronométré

- **Livre** : `cadence-under-load` (la barre et la règle, la charge processeur, la charge GPU par copies
  étalonnées, la lecture des marqueurs, le plein écran sans bord) ; la part chronométrée d'`idle-host`
  (temps GPU et réveils par seconde).
- **Fichiers** : `crates/t3dd_test_scenes/src/host_scenes/{cadence.rs,idle_timed.rs}`,
  `crates/t3dd_test_scenes/tests/host_scenes_cadence.rs` ; accordées : leurs lignes de
  `src/host_scenes/mod.rs`, sa ligne de `src/catalogue.rs`, `thresholds/cadence-under-load/**`, les fichiers
  de seuils du régime chronométré sous `thresholds/idle-host/`.
- **Essais** : `report_head_says_fullscreen_and_the_display_read`, `cadence_reads_display_times_not_submit_times`,
  `cadence_red_under_jitter_load`, `fullscreen_is_borderless_by_default`.
- **Attend** : `mires-L4`, `mires-L5` ; `presentation-L3` (les marqueurs ; il amène `gpu-L7` et
  `gpu.timing.get`) ; **E-PRS-2** (bloquante : les marqueurs lus d'un module).
- **Fini quand** : ses essais sont verts ; la série des paires de charges jouée en plein écran sur la machine
  de mesure, publiée avec « plein écran : oui ».

### `mires-L7` — la latence

- **Livre** : `latency` inscrite par référence (la scène du protocole de `bench/latence`, §3.5), son défaut
  volontaire `late_read` par le crochet d'essai de la présentation.
- **Fichiers** : `crates/t3dd_test_scenes/src/host_scenes/latency.rs`,
  `crates/t3dd_test_scenes/tests/host_scenes_latency.rs` ; accordées : sa ligne de `src/host_scenes/mod.rs`,
  sa ligne de `src/catalogue.rs`, `thresholds/latency/**`.
- **Essais** : `latency_red_under_late_read`.
- **Attend** : `mires-L3`, `mires-L5` ; `bancs-L1` (qui suit `exemple-L2` et `presentation-L3`) ;
  **E-PRS-1** (bloquante : le crochet d'essai qui retarde la caméra, texte exact au fichier 009).
- **Fini quand** : `latency_red_under_late_read` vert ; `latency` au catalogue.

### `mires-L8` — la mémoire de la carte, par catégorie

- **Livre** : la mire `gpu-memory` (§3.5) sur le backend de référence, puis sur le backend natif de la
  machine ; ses deux mutants.
- **Fichiers** : `crates/t3dd_test_scenes/src/gpu_scenes/{mod.rs,memory.rs}`,
  `crates/t3dd_test_scenes/tests/gpu_scenes_memory.rs` ; accordées : la ligne `mod gpu_scenes` de
  `src/lib.rs`, sa ligne de `src/catalogue.rs`, `thresholds/gpu-memory/**`, la ligne `t3dd_gpu` de
  `Cargo.toml` (au premier de `mires-L5` et `mires-L8` qui fusionne).
- **Essais** : `gpu_memory_every_byte_has_a_category`, `gpu_memory_proof`,
  `gpu_memory_red_under_leak_on_unload`, `gpu_memory_red_under_churn_at_rest`.
- **Attend** : `mires-L3` ; **E-GPU-4** (bloquante : l'état de la mémoire lu d'un module). Ne demande aucune
  fenêtre : il peut partir avant `mires-L5`.
- **Fini quand** : ses essais sont verts sur le backend de référence en CI, chacun vu rouge sous son mutant.

### `calibreur-temps-0b` — la fenêtre Réglages qui applique aussitôt (lot de l'éditeur)

- **Livre** : la décision F du §3.14.2 : plus de bouton Appliquer ; chaque valeur écrite dès qu'elle change,
  dans la source de la décision E (1) ; **Annuler** rejoue, pour chaque ligne changée depuis l'ouverture, la
  valeur d'avant dans sa source, ou l'en retire ; **OK** garde et ferme. Il retire le modèle des valeurs en
  attente (`staged`), la question avant de fermer, les essais à blanc d'une valeur en attente ; il garde la
  provenance de chaque ligne à son premier changement.
- **Fichiers** (spec de l'éditeur, 013, rang 3) : `crates/t3dd_editor/src/config.rs`,
  `crates/t3dd_editor/src/engine_settings.rs`, `crates/t3dd_editor/src/settings_origin.rs`,
  `crates/t3dd_editor/src/labels.rs` ; et `crates/t3dd_editor/src/settings_target.rs` (modèle des valeurs en
  attente, point 8 de 018).
- **Essais** : `the_settings_window_applies_each_value_at_once_and_cancel_puts_back_the_values_from_before` ;
  les 17 essais qui disent la règle d'Appliquer sont réécrits pour la règle neuve (règle « essais de
  l'ancienne règle »).
- **Attend** : `calibreur-apercu` (fusionné). Part avant le temps 3 du calibreur.
- **Fini quand** : son essai est vert ; aucun bouton Appliquer ; relecture complète et conformité passées.

### Les autres temps du calibreur (lots de la spec de l'éditeur)

| Temps | Lot (spec de l'éditeur, 013) | Ce qu'il attend de cette spec |
|-------|------------------------------|-------------------------------|
| fin du temps 1 (l'image d'essai suit les réglages) | `calibreur`, temps 1 | E-GPU-3 |
| 2b (la fenêtre d'une vue détachée) | `calibreur`, temps 2b | rien |
| 3 (les mires de comptes dans l'éditeur) | `calibreur`, temps 3 | `mires-L3` ; `calibreur-temps-0b` |
| 4 (les mires de la fenêtre lancées dans leur fenêtre) | `calibreur`, temps 4 | `mires-L5`, puis `mires-L6`, `mires-L7` |
| 5 (les mires d'image dans des volets) | pas 11 de la spec de l'éditeur | E-EDI-2 ; les mires d'image (P3) |

Essais du temps 3, nommés ici parce qu'ils jugent la part moteur : `the_counts_of_a_scene_follow_a_setting_at_its_next_boundary`,
`reading_the_counts_allocates_nothing_in_the_editor_loop`, `a_module_setting_reloads_the_module_not_the_program` ;
du temps 4 : `a_window_test_scene_opens_in_the_window_of_its_program`. Essais du temps 1 qui attendent E-GPU-3 :
`a_setting_changed_with_a_scene_open_reaches_it_once`, `dragging_a_setting_relaunches_once_with_the_last_value`,
`cancel_in_the_settings_window_puts_back_what_the_open_scenes_ran_with`.

### Les lots des familles de l'image

Une crate par famille (ou groupe de familles), un lot par mire, nommés par les specs des systèmes jugés
(fichier 009, E-REN-1 à E-P10-1). Chacun attend `mires-L3` et le premier lot du système jugé. Fini quand la
mire est verte et son mutant rouge, avant la fusion de tout lot qui touche ce système (R7).

### Ce qui part, et dans quel ordre

`mires-L1a` part dès la validation : il n'emploie que des crates fusionnées. Il prend la place de
l'optimisation du moteur déjà écrit (DEC-285 (1)) ; l'ordre entre lui et les autres travaux de cette place
est celui que tient l'agent qui conduit (DEC-266, DEC-285). Ensuite, chaque lot part dès que ses dépendances
sont fusionnées. `mires-L2` et `mires-L3` ne dépendent que de `mires-L1a` (et `mires-L3` aussi de ses trois
exigences) et ne possèdent aucun fichier commun, hors des lignes accordées de `Cargo.toml` et `src/lib.rs` :
ils peuvent avancer en parallèle. `mires-L1b` attend le lot de l'ECS. `mires-L4` et `mires-L8` suivent
`mires-L3`. `mires-L5` attend la porte de P1. `mires-L6` et `mires-L7` suivent `mires-L5`, attendent les
marqueurs, et pour `mires-L7` le banc de latence et le crochet d'essai.

**Les lots de P2 en cours et leurs mires** (DEC-285 (2)). Les lots du chemin de la première fenêtre
(`gpu-L3` à `exemple-L1`, [table des lots de P2](../000-presentation-du-chantier/002-table-des-lots.md)) sont
passés sans mire, faute de fenêtre (§13.1). Ensuite : `idle-host` (`mires-L5`) part après `exemple-L1` ;
`presentation-L2` ne fusionne qu'avec `idle-host` vert ; tout lot qui touche le rythme, la présentation ou la
soumission après `presentation-L3` ne fusionne qu'avec `cadence-under-load` verte, puis, après `bancs-L1`,
avec `latency` verte (R7, E-PRS-4).
