# Shaders et pipelines — 12. Plan de tests et de mesures
Index : [Sommaire et validation](001-shaders-et-pipelines-sommaire-et-validation.md)

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-3 (tel qu'il est promis) | une sortie de livraison chargée puis jouée 60 s, réglages par défaut ; le compteur `created_after_load` de `gpu` (toutes causes) | `no_pipeline_created_after_load` (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §12, gardé tel quel, lot `gpu-L6`) ; `whole_inventory_prepared_before_load_done` (`shader-L1`) ; `bench/pipelines-chargement` | 0, bloquant |
| C-3 sous la lecture (a) de la question 1 (seulement si elle est tranchée ainsi) | la même scène, plus le scénario progressif ; le compteur par cause de `gpu` (G-S4) | `no_on_demand_creation_with_complete_inventory` (`shader-L1`, écrit seulement alors) ; `bench/pipelines-chargement` | `on_demand` = 0, bloquant ; les autres causes publiées |
| D6, EX-21 | 100 cas imprévus injectés | `bench/pipelines-imprevus` | aucune image au-delà de la période + 0,5 ms due à eux ; image égale à la tolérance du §3.9 |
| Q-4 | temps de la porte : à froid, avec cache, avec archive ; **à un worker et à tous** ; ordres `longest_first`, `first_use`, `declared` comparés | `bench/pipelines-chargement` | proposé ≤ 1 s pour 2 000 pipelines avec cache ou archive |
| C-6 et créations d'avance (lecture (a)) | scénario « chargement progressif » avec et sans `Ahead` | `bench/pipelines-chargement` | C-6 tenu ; fixe `shader.ahead.max_per_second` |
| Poids du paquet | octets par API, mémoire tenue, pipelines résidents | `bench/pipelines-chargement` | publié |
| EX-20, Q-3, budgets | axe joué sous trois sortes ; comptes des recettes | `bench/shader-variantes` | publié par API ; fixe les défauts des budgets |
| EX-9 | enregistrement → pipeline prêt ; temps d'image de l'éditeur pendant 20 compilations | `bench/shader-rechargement` | médiane ≤ 250 ms ; p99 de l'image ≤ sa période |
| Temps de compilation | par travail, lancement contre bibliothèque, cache ; mémoire de pointe d'un `slangc` ; p99 (fixe `job.deadline_ms`) | `bench/shader-compilation` (préparatoire) | règle de bascule du §3.11 |
| B-GPU-7 | Metal 4 : création, archive, non spécialisé contre spécialisé, sérialiseur ; Metal 3 : création par fonction de fin, compilation concurrente maximale allumée et éteinte | `bench/prep-gpu-pipelines` | décide `pieces.mode` |
| B-GPU-8 | les chaînes vers Metal dont l'outil est admis : (1) `slangc` vers `metallib` directement (capacité `metallib_4_0`), (2) par MSL et `metal`, (3) par SPIR-V et `spirv-cross` ; la chaîne (4), par DXIL et le convertisseur d'Apple, **attend la question 7** (DXC) et la lecture de la licence du convertisseur : déclarée « non mesurée », sans conclure contre elle ; disposition scalaire ; shaders de tuile ; couverture de rust-gpu 0.11.0 (seconde partie, après la question 5) | `bench/prep-shaders-metal` (préparatoire, lot `bench-prep-shaders-metal`, le nom de `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` §14.1 ; peut partir tout de suite) | compare les chaînes de Metal sans GPU, et décide le chemin Rust ; la chaîne de Metal se choisit après la mesure de leur vitesse sur le GPU, à la ligne 235 (spec 332, lot `shader-build-L1`) (choix du mainteneur, 2026-12-21) |
| C-8 | parité des domaines `shader` et `shader_build` | `parity_mcp_schemas`, `parity_utcp` | 100 % |
| C-9 | couverture des réglages `shader.*` et `shader_build.*` | `settings_coverage` | 100 % |

**Un essai qui exige une carte, des shaders scellés ou `slangc` ne compte jamais comme passé sans
avoir tourné.** Il se range **sous le garde qui existe déjà** (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md) point 6,
amendement [`049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md) points 7 et 16), sans étape neuve ni amendement :

1. **le module `sealed_tests`** de sa crate (`src/sealed_tests/mod.rs`, un fichier par lot dessous, `src/sealed_tests/<lot>.rs`, pour que deux lots ne possèdent jamais le même fichier ; compilé dans la bibliothèque, lu
   par `--lib`) ; chaque essai y porte `#[ignore = "run by the step sealed-draw of tools/check.sh, with
   the sealed test shaders"]` : ni `test` ni `test-all-features` ne le lancent ;
2. **l'étape `sealed-draw`** de `tools/check.sh` le lance, après avoir compté elle-même les essais du
   module (`--ignored --list`), et exige « N passed » et aucune ligne `skipped:` ;
3. **`sealed_crates`** : le lot qui écrit le premier essai scellé d'une
   crate y ajoute la crate, une ligne (la seule qu'il écrive dans le script, par exception
   dite à son départ) ; une crate de `sealed_crates` sans essai scellé fait échouer l'étape là
   où le sceau a compilé.

**Sans `slangc`**, l'essai lancé par son nom est **sauté et le dit** (`skipped: no slangc`, ou
`skipped: no sealed test shaders (run cargo xtask call dev.test_shaders.generate and export what it
says)` sans le paquet), comme le veut `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md` ; l'étape, sur un hôte d'Apple où le sceau n'a
pas trouvé `slangc`, ne lance rien et dit « not run, slangc is missing on this Apple host ». **Hors des
systèmes d'Apple**, les modules scellés de ces crates sont vides au premier temps (`#[cfg(target_vendor
= "apple")]`, comme ceux des crates de Metal) : la chaîne mesurée est celle de Metal, et le sceau ne
cherche pas `slangc` hors d'Apple (il y dit `not_apple`). Leurs essais sous Vulkan et Direct3D 12
viennent avec une machine de ces API (DEC-148), sous le même garde élargi alors (demande à
`008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, §13.6, prérequis d'aucun lot). **Les essais de `shader-L1` qui créent un pipeline** prennent la clé de la machine. Ils lisent le paquet
d'essai que fait l'outillage (`T3DD_TEST_SHADERS`) : **les sources de `dev.test_shaders.sources`**, au
défaut `crates/t3dd_metal_bridge/tests/shaders/` (`triangle.slang`, `depth_pair.slang`,
`write_args.slang`, écrites par `metal-pont-dessin`), compilées en `metallib` et signées par la clé de
la machine ; aucune source neuve. Ils l'enveloppent dans le format `rkyv` par `t3dd_shader_package`
**sans rien signer** (la table et sa signature reprises telles quelles) et le donnent au **moteur de
référence** de `t3dd_gpu`, construit sous la clé que posent les étapes de `tools/check.sh`. **Le moteur
de référence ne vérifie pas le sceau aujourd'hui** (`crates/t3dd_gpu/src/reference/` n'a pas de
`verify_package`) : **demande G-S9 à `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`** (§13.6), portée par **`gpu-L6`**, qui écrit déjà la
création des pipelines dans ce moteur : il vérifie le sceau comme les frontières (signature de la table
sous `gpu.shader.trust_key`, empreinte de chaque artefact comparée en lisant ses octets, capacités
comparées à celles qu'il porte), avec les mêmes refus (`gpu.artifact_unsealed`,
`gpu.artifact_needs_unsupported`) ; il n'exécute pas les octets `metallib`, il les empreinte seulement.
Sans G-S9, ces essais ne prouveraient rien du sceau : `shader-L1` attend donc `gpu-L6` avec G-S9.
**L'essai de la clé étrangère** (`foreign_key_package_refused`) signe sa table par une graine d'essai
fixe **au moyen de `t3dd_shader_build::signing::sign`**, la seule écriture de la signature, jamais un
appel direct à `ed25519-compact`. Il **vit dans `t3dd_shader_build`** (module scellé, lot
`shader-build-L1`), qui prend `t3dd_shader` et le backend de référence en dépendances de développement,
et non dans `t3dd_shader` : une dépendance de développement de `t3dd_shader` (couche 2) vers
`t3dd_shader_build` (couche 5) serait refusée par le contrôle des couches, qui juge **toutes** les
arêtes, celles de développement comprises (`UpwardDependency`, `xtask/src/crate_graph/layers.rs`) ;
le contrôle `tool-in-game`, lui, ne suit que les dépendances normales. Le refus d'une clé étrangère par
le backend de référence lui-même est essayé par `gpu-L6` (G-S9).

Dans la table, **(scellé)** marque un essai du module `sealed_tests`, sous le garde ci-dessus (il
exige une carte, des shaders scellés ou `slangc`) ; les autres sont des essais ordinaires.

| Essai | Lot |
|-------|-----|
| `package_read_is_one_pass` ; `signed_table_form_is_unchanged` (la forme de l'outillage, octet pour octet, sur une table fixée dans l'essai ; faute : un mot écrit gros-boutiste) | `t3dd_shader_package` : le premier à `shader-L1`, le second avec l'écrivain, à `shader-build-L1` |
| `layout_mismatch_refused_at_load`, `variant_lookup_allocates_nothing`, `idle_shader_module_does_nothing_per_image`, `unknown_pipeline_in_a_shape_is_refused`, `wait_offline_refused_on_real_time_clock`, `package_is_read_by_a_background_work` (la lecture posée par `spawn_background`, rendue par `background_done` ; faute : une lecture au point de service, l'essai compte les lectures faites hors du travail), `variant_table_rebuilt_off_the_service_point` ; et, **(scellé)**, ceux qui vérifient ou créent depuis le paquet d'essai de l'outillage : `shared_struct_layout_checked_at_load`, `no_image_waits_on_a_pipeline`, `unforeseen_draws_with_branching`, `unforeseen_counted_once`, `whole_inventory_prepared_before_load_done`, `nothing_created_after_load_by_default`, `shape_pipeline_list_admitted_into_the_gate`, `gpu_chosen_list_slot_falls_back_without_waiting`, `prepared_key_is_the_drawn_key`, `pipelines_stay_resident_by_default`, `reconfigure_keeps_old_render_until_ready`, `level_switch_creates_nothing`, `compute_pipelines_prepared_at_load`, `missing_capability_is_named`, `package_load_unload_round_trip`, `package_in_use_is_not_unloaded` | `shader-L1` |
| `same_sources_same_package_bytes`, `same_sources_same_bytes_by_the_compilers_of_the_machine` (étape `sealed-draw` ; faute : la bibliothèque écrite par `slangc` seul), `job_cache_hit_compiles_nothing`, `budget_exceeded_fails_the_build`, `new_axis_reports_its_cost`, `generated_files_follow_the_hash_of_their_sources`, `machine_key_is_the_one_of_the_tooling` (la graine lue par l'outil et par l'outillage dans un même dossier de données d'essai donne la même clé publique ; faute : une seconde graine), `compiler_crash_fails_one_job`, `hung_compiler_tree_stopped_at_deadline`, `cancel_stops_every_compiler_tree`, `no_worker_waits_on_a_process`, `slangc_found_in_the_shared_order` (réglage, puis variable, puis chemin) ; **(scellé)** : `foreign_key_package_refused` (une table signée par une graine d'essai fixe, par `signing::sign`, refusée par `gpu.verify_package` du backend de référence), `shared_structs_match_their_slang_source`, `bindings_out_of_date_fail_the_check`, `push_layout_identical_on_all_targets`, `push_block_outside_its_shape_is_refused`, `bindings_follow_the_convention`, `capabilities_read_from_the_compiled_bytes` (SPIR-V : `OpCapability` traduites ; une capacité sans traduction refusée ; DXIL après la question 7), `branching_matches_specialized_image`, `float_targets_compared_with_relative_tolerance` | `shader-build-L1` |
| `tool_runs_start_and_end_without_polling`, `tool_run_past_its_deadline_stops_its_tree`, `tool_runs_past_capacity_answer_busy`, `programs_on_path_finds_the_first` | lot de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`core-lancements-ponctuels`, demande du §13.6) |
| `constant_axis_creates_no_program` (scellé), `axis_measure_writes_three_kinds` (scellé) | `shader-constantes` |
| `fast_link_compiles_no_code` (scellé) | `shader-morceaux` |
| `driver_change_recompiles_at_next_load_only`, `inventory_complete_without_capture`, `archive_hit_skips_compile` (scellé), `one_state_database_per_xbox_output` | `shader-archives` |
| `reload_keeps_old_pipeline_until_new_ready`, `reload_error_points_to_file_and_line`, `reload_uses_shader_objects_on_vulkan` (scellé ; sur une machine Vulkan, DEC-148), `save_by_rename_is_seen_once`, `unchanged_content_compiles_nothing`, `idle_service_reads_no_file`, `watch_failure_falls_back_to_polling` | `shader-rechargement` |
| `rust_target_blocked_until_bench`, `no_nightly_outside_isolated_tools` (extension de l'essai de T-WEB-10) | `shader-rust` |
| `release_after_unload_by_use_not_by_timer`, `no_on_demand_creation_with_complete_inventory` | `shader-d-avance` (seulement si la question 1 est tranchée (a)) |
| `target_mismatch_is_refused_at_graph_compile`, `fallbacks_declared_with_their_pipeline` | `graphe-accord-pipelines` (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`, demande du §13.6) |

**Module** : le poids de `t3dd_shader` dans un jeu livré est publié avec et sans lui. **Exemple** :
`examples/p2-fenetre` dessine son triangle par un pipeline préparé à la porte (`exemple-L3`).


#### Règles de réalisation

Chaque règle porte un identifiant stable `Rk.n`, cité par les autres parties.

**R2.5** **L'essai promis `signed_table_form_is_unchanged`** (§12) vit dans `t3dd_gpu_words` (`src/seal.rs`), sous ce nom. C'est le seul essai qui tient les octets de la forme : la table de deux artefacts, fixée octet pour octet, écrite puis relue. Sa faute reste la même : un mot écrit gros-boutiste. Les essais du backend de référence (`reference_reads_the_table_form_of_the_writer`) et de l'outillage (`the_signed_table_has_its_form`) vérifient l'aller-retour entre l'écrivain et le lecteur, sans recopier les octets. La ligne du §12 « `t3dd_shader_package` : […] le second avec l'écrivain, à `shader-build-L1` » se lit : « `t3dd_gpu_words`, avec l'écrivain, par la chasse aux doublons (lot 55) ».

**R3.17** **Les essais scellés tournent sur le backend de référence, ouvert et armé par le module `gpu`** (`gpu.backend = reference`), pas sur la carte : la réalisation de Metal ne vérifie aucun paquet et ne crée aucun pipeline encore (`gpu.path_blocked`), alors que la référence vérifie la signature sous la clé du build et hache chaque artefact comme une frontière, sans exécuter ses octets. L'essai `prepared_at_load_then_drawn_without_creation` lit le paquet d'essai de l'outillage (`T3DD_TEST_SHADERS`, signé par la clé de la machine), en fait un paquet du format du moteur (chaque artefact au rang de son empreinte dans la table signée), le charge, prépare l'inventaire (une création à la fois), demande pour le chargement une variante encore dans la file (escalade, sa place dans la porte gardée), sert le module `gpu` jusqu'à l'ouverture de la porte (trois créations, aucune en échec), puis, après le chargement, sert une valeur imprévue par la variante à branchements sans créer (`after_load` de `gpu` à zéro, C-3). Le premier essai sur la carte vient avec le lot de Metal qui crée les pipelines.

**R3.32** **Essais écrits par le départ de `shader-L1`.** `t3dd_shader_package` : `package_read_is_one_pass` (§12 ; un seul contrôle d'octets pour une lecture entière, compté sur le fil ; les octets d'un artefact sont dans le tampon lu ; faute : un contrôle par accès, ou une copie), `same_package_same_bytes`, `bytes_that_are_no_package_are_refused`, `another_version_is_refused`, `rank_past_its_list_is_refused`, `overlapping_axes_are_refused`, `package_file_is_read_whole`. `t3dd_shader` : `variant_lookup_allocates_nothing` (§12 ; recherche trouvée, repliée, imprévue et déposée, et remplissage d'une liste, zéro allocation comptée par `allocations_of!`), `the_chain_of_fallback_gives_the_best_ready`, `the_fallback_follows_its_setting`, `a_full_queue_loses_the_deposit_counted`, `a_list_keeps_its_indices_and_falls_back` (la part sans carte de `gpu_chosen_list_slot_falls_back_without_waiting`), `many_variants_are_all_found`, `unforeseen_counted_once` (§12, renommé ; sa part sans carte), `the_gate_opens_when_every_creation_ended`, `longest_first_with_the_engine_at_the_head`, `an_urgent_need_passes_to_the_head`, `values_are_read_by_their_bit_ranges`, `a_constant_axis_is_prepared_as_a_program_one`, `layout_mismatch_refused_at_load` (§12), `unknown_pipeline_in_a_shape_is_refused` (§12), `wait_offline_refused_on_real_time_clock` (§12), `unknown_recipe_and_package_are_refused`, `stages_follow_the_sort`, `package_is_read_by_a_background_work` (§12), `variant_table_rebuilt_off_the_service_point` (§12), `idle_shader_module_does_nothing_per_image` (§12 ; zéro allocation comptée), `the_module_declares_itself`, `the_rules_follow_the_host`, `capture_text_is_sorted_and_named`, `clear_forgets_the_capture`, et, scellés, ceux du R3.28 (l). Tour 5 (R3.29) : `a_page_of_the_list_survives_an_unloading`, `a_list_counts_its_misses_once`, `the_needs_count_the_pipelines_asked_of_the_layer`, `the_gate_sees_a_failure_made_before_it`, `a_request_for_the_loading_sees_a_failure_made_before`, `a_declared_structure_is_named_by_the_package`, `every_code_keeps_its_number`, `the_recipes_are_found_by_their_names`, `each_duration_in_its_bucket`.

**R6.12** **Essais écrits au départ de `shader-build-L1`.** Les essais ordinaires de la chaîne lancent un compilateur d'essai (`src/tests/fake_compiler.sh`) : ils passent sans `slangc`. Les essais scellés (`src/sealed_tests`) lancent les vrais outils et calculent sur la carte d'un Mac, à l'étape `sealed-draw`. Sans `slangc`, ils disent qu'ils sont sautés. L'image des essais est calculée dans deux tampons, en pas de 8 bits et en réels.
