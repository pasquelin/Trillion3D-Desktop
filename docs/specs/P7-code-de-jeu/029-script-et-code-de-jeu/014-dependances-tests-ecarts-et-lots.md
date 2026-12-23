# code de jeu — 10. Stack et dépendances ; Frontières non Rust ; 12. Tests et mesures ; 13. Écarts, risques, questions ; 14. Lots
Index : [code de jeu](006-code-de-jeu-sommaire-et-validation.md)

## 10. Stack et dépendances

Versions et licences lues sur crates.io le 2026-12-18 (API publique de crates.io ; étude `005-…` §10 pour
les autres). La chaîne entière se contrôle au lot par `tools/check.sh deny` avec les options retenues
(DEC-061) ; une licence hors de la liste blanche arrête le lot et remonte au mainteneur.

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| hôte WebAssembly : carburant, époque, limiteur, composants, interpréteur sans mémoire exécutable (P7 ; extensions de P8) | **Wasmtime 51** : offert (carburant à coût par opérateur depuis 43, époque, `ResourceLimiter`, modèle de composants, Pulley) | Wasmi 2.0.6 : carburant stable, appel reprenable, 2 à 2,5 fois Pulley (DEC-361) ; **composants non pris en charge** | **tranché par DEC-361** : Wasmi 2 sur les cibles sans compilation à la volée ; l'hôte extrait le module de base du composant et l'appelle par l'ABI canonique réduite à `step`, `on-stop`, `log`, `draw` ; Pulley en repli |
| validation d'un module avant chargement (P7) | **wasmparser 0.264** : offert | écrire un lecteur : refusé (format vivant) | — |
| liaisons côté auteur de mod (P7) | **wit-bindgen 0.64.1** : offert | liaisons écrites à la main : plus de code | — |
| mise en composant d'un module (outil, P7) | **wit-component 0.264** : offert | l'outil `wasm-tools` en ligne de commande | — |
| correctif binaire du code Rust (P7, développement seulement) | **subsecond 0.7.10** : offert sur les trois bureaux ; crate de tête seule | bibliothèque dynamique (`libloading` 0.9.1, ISC) : `unsafe` à nous, `TypeId` qui changent | mode des espaces de travail : `subsecond` 0.8 (alpha, ticket 6099 sous Windows MSVC) ; l'hôte monolithique (partie 009, §3.16) d'ici là |
| protocole de l'outil de correctif (développement) | **dioxus-devtools 0.7.10** (`connect`) : offert ; tire `dioxus-core`, `dioxus-signals`, `tungstenite` 0.28 | notre client du protocole (`tungstenite` et `subsecond-types`) : plus de code à tenir | **tranché par DEC-359** : `dioxus-devtools` en dépendance de développement, jamais dans le jeu livré |
| outil qui compile et lie les correctifs (développement, jamais lié) | **dioxus-cli 0.7.12** (`dx`) : seul porteur de « ThinLink » (doc de `subsecond`) | aucun | — |
| convertisseur de dialogues Yarn (outil, facultatif) | `yarnspinner` 0.10.0 : offert | rien (convertisseur absent) | bloqué tant que la licence du langage Yarn n'est pas lue |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `wasmtime` | `=51.0.2` (montée depuis `50` au manifeste racine) | `default-features = false` ; `runtime`, `cranelift`, `pulley`, `component-model`, `pooling-allocator`, `cache`, `parallel-compilation` ; **sans** `profiling` (qui tire `ittapi`) ni `wasi` | Apache-2.0 WITH LLVM-exception | `ittapi` seulement sous `profiling` (GPL-2.0-only OR BSD-3-Clause, admise par la branche BSD, `deny.toml`) ; le reste : à résoudre au lot | admise, sous réserve de `deny` au lot |
| `wasmparser` | `0.264.0` | `validate` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | à résoudre au lot | admise |
| `wit-component` | `0.264.0` | sous l'option `tool` de `t3dd_wasm_host` seulement | idem | à résoudre au lot | admise |
| `wit-bindgen` | `0.64.1` | dans `t3dd_mod_guest` seulement | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | à résoudre au lot | admise |
| `wasmi` | `2.0.6` | interpréteur par défaut des cibles sans compilation à la volée (DEC-361) | MIT/Apache-2.0 | à résoudre au lot | admise |
| `subsecond` | `0.7.10` | option `hot` de `t3dd_ecs` (D-1) et `t3dd_hot_reload` ; marque `development` | MIT OR Apache-2.0 | `subsecond-types` (MIT OR Apache-2.0) ; le reste à résoudre | admise |
| `dioxus-devtools` | `0.7.10` | `t3dd_hot_reload` seulement | MIT OR Apache-2.0 | `dioxus-core`, `dioxus-signals`, `dioxus-cli-config`, `dioxus-devtools-types` (MIT OR Apache-2.0, crates.io), `tungstenite` 0.28, `serde_json`, `tracing`, `thiserror` ; chaîne complète à résoudre | admise sous réserve de `deny` (DEC-359) |
| `yarnspinner` | `0.10.0` | option `yarn_import` de `t3dd_dialogue`, hôte `tool` | MIT OR Apache-2.0 | à résoudre | **en attente** de la lecture de la licence du langage |

Dépendances déjà au dépôt, réemployées : `blake3`, `serde`, `serde_json`, `toml_edit` (lecture du
manifeste d'un mod par le lecteur des réglages). Aucune dépendance n'entre dans un jeu livré sauf
`wasmtime`, `wasmparser` (module `mods` pris) ; `subsecond` et `dioxus-devtools` ont la marque
`development` (`dev.shipped_build.check`).

**Ce que changer de bibliothèque toucherait** (DEC-102, troisième critère) :

| Bibliothèque | Ce qui la touche | Ce qu'un changement coûterait |
|--------------|------------------|-------------------------------|
| Wasmtime | `IsolatedRuntime` seul (`W/src/runtime/**`) ; le reste de l'hôte parle à nos types | réécrire ce module ; le format des mods, le manifeste, les droits, les plafonds ne bougent pas |
| `subsecond` | `CodeReloader` (réception et application) et la fonction `hot_call` d'`ecs` | réécrire deux fichiers ; le chemin de la relance avec état gardé ne dépend d'aucune bibliothèque |
| `wit-bindgen` | `t3dd_mod_guest` seul | les mods déjà publiés gardent leur format binaire (le monde WIT est à nous) |

**Bibliothèques avec `unsafe` dont ce système dépend** : Wasmtime (Bytecode Alliance ; fuzzing continu,
processus de divulgation des failles et avis publiés, doc « Security », lue le 2026-12-18) ; `subsecond`
(équipe Dioxus ; « ne modifie pas la mémoire du processus », table de sauts fournie par l'outil, doc de la
crate) ; `wasmparser` (Bytecode Alliance).

### Frontières non Rust

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_code_patch_bridge` (neuve, marque `development`, hôtes de bureau ; **accordée par DEC-359** (écart à T-JEU-2 accordé) ; dossier de DEC-083 et DEC-086 fait par l'agent qui conduit **après** `prep-recharge-code`, DEC-203 ; sa ligne de `tools/frontieres-autorisees.txt` est écrite par lui seul) | `subsecond` 0.7.10 | 2026-12-18 : doc de `subsecond` (docs.rs, <https://docs.rs/subsecond/0.7.10/subsecond/>) : `apply_patch` et `get_jump_table` sont `unsafe` ; `call`, `HotFn`, `register_handler` sont sûrs ; doc de `dioxus-devtools` 0.7.10 (<https://docs.rs/dioxus-devtools/latest/dioxus_devtools/>) : `connect_subsecond` « implémente le protocole » et applique les correctifs, `connect` rend les messages à un rappel ; étude `003-…` §3.8 (bibliothèque dynamique : aucune voie sûre) | `connect_subsecond` est sûr mais applique la table **à la réception** (à vérifier au banc), au milieu d'un pas : T-JEU-6 (échange entre deux pas) ne tient plus ; garder la table pour l'appliquer au lot de service demande `apply_patch`, marqué `unsafe` par la crate | `apply_kept_table(table) -> Result<(), PatchError>`, `current_table() -> Option<JumpTable>` ; rien d'autre |

Rien d'autre : la sentinelle n'emploie que des atomiques de la bibliothèque standard et le veilleur de 023
(D-3, accordé par 023) ; l'hôte des mods n'appelle que l'API sûre de Wasmtime et de Wasmi.

## 12. Plan de tests et de mesures

### 12.1 Critères

| Critère | Comment il est mesuré | Banc ou essai | Seuil |
|---------|-----------------------|---------------|-------|
| délai modification → effet en jeu, corps de fonction (brief, EX-16) | de l'écriture du fichier à la première image où la sortie du système change ; médiane et 95e centile de 20 essais | `bench/iteration-code-de-jeu` | médiane ≤ 2 s ; 95e centile ≤ 5 s (C-1 en plancher) |
| délai, système ajouté | idem | idem | médiane ≤ 3 s |
| délai, disposition changée (relance) | idem, état comparé par empreintes | idem | médiane ≤ 8 s ; 100 % des champs `saved` gardés |
| pause de l'échange | durée du lot de service qui échange | idem | ≤ `frame.reload.max_pause_steps` (existant) |
| C-1 | build incrémental d'une crate de jeu | outillage de P0 ; `prep-liaison-rechargement` | < 5 s |
| C-2 | allocations dans les systèmes chauds de ce design (minuteries, reprises, conditions, caméra, attributs, quêtes, appel d'un mod en régime) | essais d'allocation par module | 0 |
| C-5 | coût d'un pas sans échéance, sans événement, sans entrée | `idle_timers_plan_nothing`, `quest_costs_nothing_without_event`, `watch_sleeps_with_the_loop` | aucun nœud de ce design planifié ; aucun réveil de la sentinelle au repos |
| C-8, C-9 | parité des commandes et couverture des réglages | essais communs | 100 % |
| surcoût de la panique attrapée | `prep-panne-systeme` | taille, vitesse du graphe, récupération | dans le bruit (DEC-204), sinon au mainteneur |
| surcoût de la sentinelle | `prep-sentinelle` | pas de 10² et 10³ systèmes, avec et sans | ≤ 0,5 % du temps d'un pas ; détection ≤ `warn_steps` + une période |
| appel d'un mod | `prep-mods-appel` | lot de 1, 16, 256, 4 096 lignes | ≤ 50 µs par mod et par pas à 10³ lignes en natif (à confirmer) |
| moteur d'exécution des mods | `prep-mods-moteurs` | temps par pas, médiane et 99e centile | un mod type sous la moitié d'un pas de 8,3 ms en interprété |
| déterminisme des mods | `prep-mods-determinisme` | sorties bit à bit, carburant égal | identiques sur Cranelift et Pulley (macOS) ; autres architectures conçues |
| sauvegarde en fond | `prep-sauvegarde-fond` | 99e et 99,9e centiles du temps d'image pendant l'écriture | écart ≤ 0,5 ms au 99,9e centile contre sans sauvegarde |
| caméra | `prep-camera-collision` | requête en lots, saccade d'angle | 64 caméras ≤ 0,1 ms par pas ; aucune inversion de sens de la distance dans les cinq scénarios |
| attributs | `prep-effets-jeu` | drapeau sale contre recalcul complet | ≥ 5 fois plus rapide à 1 % de changement, 10⁵ entités |

### 12.2 Bancs (fiches au gabarit `docs/regles/gabarits/banc.md`)

| Banc | Question | Écrit par | Plateformes |
|------|----------|-----------|-------------|
| `prep-recharge-code` | correctif binaire, hôte monolithique contre mode des espaces de travail, bibliothèque dynamique, relance : délai, état gardé, échecs | agent de mesures, avant le lot `code-de-jeu-rechargement-correctif` (bibliothèques tierces seulement) | macOS mesuré ; Windows, Linux conçus |
| `prep-liaison-rechargement` | éditeur de liens, liaison dynamique, Cranelift : C-1 | agent de mesures | macOS |
| `prep-etat-recharge` | sérialiser, relancer, relire : durée à 10³, 10⁵, 10⁶ entités | lot `code-de-jeu-rechargement-relance` | macOS |
| `prep-panne-systeme` | coût de `panic = "unwind"` | agent de mesures (P1 l'attend déjà) | macOS |
| `prep-sentinelle` | coût du battement, retard, piles sous macOS arm64 | lot `code-de-jeu-sentinelle` | macOS |
| `prep-mods-moteurs`, `prep-mods-appel`, `prep-mods-determinisme` | moteur, coût d'appel, déterminisme | agent de mesures (Wasmtime, Wasmi, sans moteur) puis lot `code-de-jeu-mods-hote` | macOS ; x86-64 conçu |
| `prep-recharge-appareil` | systèmes interprétés sur iPhone | lot `code-de-jeu-rechargement-appareil` | conçu (appareil requis) |
| `prep-sauvegarde-fond`, `prep-migration-sauvegarde` | saccade, migration par cellule | lots de la sauvegarde | macOS |
| `prep-camera-collision` | lancers en lots, scénarios | lot `code-de-jeu-camera` | macOS |
| `prep-effets-jeu` | attributs et effets | lot `code-de-jeu-capacites` | macOS |
| `prep-rejeu-jeu` | surcoût d'enregistrement, plus petit écart détecté, « solo égale deux pistes » | lot `code-de-jeu-exemple` | macOS |
| `bench/iteration-code-de-jeu` | délai publié du brief | lot `code-de-jeu-exemple` | macOS ; autres conçus |
| `bench/code-de-jeu-appels`, `-minuteries`, `-modeles`, `-conditions`, `-inventaire`, `-quetes` | coûts des chemins chauds | lots respectifs | macOS |

### 12.3 Essais par lot

| Essai | Lot | Ce qu'il prouve |
|-------|-----|-----------------|
| `game_off_costs_nothing` et un essai `<module>_off_costs_nothing` par mécanique | chaque lot de module | DEC-101 |
| `game_template_denies_threads_clock_and_files`, `game_template_forbids_unsafe`, `game_api_catalog_lists_every_play_command`, `a_missing_entity_is_an_error_not_a_zero` | `code-de-jeu-socle-module` | EX-15, `SCR-F10` |
| `idle_timers_plan_nothing`, `timers_replay_identically`, `timer_dies_with_its_entity`, `waiting_allocates_nothing`, `resume_kind_rename_breaks_build`, `catch_up_each_counts_periods`, `orphaned_resume_is_kept` | `code-de-jeu-minuteries` | EX-5, EX-6, Q-6, Q-7 |
| `model_with_components_needs_no_build`, `editor_edit_rebuilds_only_the_touched_entity`, `construction_chain_is_bounded`, `model_spawn_identity_same_on_two_tracks` | `code-de-jeu-modeles-construction` | EX-3, EX-4, Q-9 |
| `job_result_is_a_dated_command`, `job_limit_holds_in_shipped_build`, `service_list_matches_modules`, `unread_contract_is_counted_in_test_output`, `profile_link_reaches_input` | `code-de-jeu-travaux-services` | EX-10 à EX-12 |
| `condition_eval_allocates_nothing`, `unknown_source_refused_at_load`, `intent_memory_within_window` | `code-de-jeu-conditions-intentions` | T-JEU-16, T-JEU-24 |
| `watch_names_the_looping_system`, `watch_suspends_on_return`, `watch_reports_then_stops`, `watch_sleeps_with_the_loop`, `watch_pauses_when_debugger_attached` | `code-de-jeu-sentinelle` | DEC-352, Q-15 |
| `patch_applies_between_two_steps`, `layout_change_never_applies_a_patch`, `panic_after_patch_reverts_table_and_photo`, `reload_same_layout_loses_no_entity` (repris d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), `a_rekeyed_world_gets_a_recipe_with_its_new_types` (reçu de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | `code-de-jeu-rechargement-correctif` | T-JEU-2 à T-JEU-6 |
| `restart_keeps_every_saved_field`, `migration_same_from_file_and_memory` (repris) | `code-de-jeu-rechargement-relance` | T-JEU-5 |
| `device_system_runs_through_mod_host` | `code-de-jeu-rechargement-appareil` | DEC-353 |
| `mod_reads_declared_tables_and_writes_declared_fields`, `mod_has_no_state_between_calls`, `mod_out_of_fuel_stops_alone`, `mod_stop_is_the_same_step_on_server_and_client`, `mod_memory_cap_holds`, `mod_entity_quota_holds`, `mod_cannot_send_unlisted_command`, `mod_never_gets_persist_destroy_external`, `revoked_grant_applies_next_step`, `invalid_module_is_refused_before_load`, `on_stop_knows_if_normal` | `code-de-jeu-mods-hote` | EX-19, EX-27, EX-28 |
| `mods_interface_generate_is_stable`, `guest_example_round_trips` | `code-de-jeu-mods-invite` | EX-28 |
| `camera_has_no_screen_zone`, `camera_never_switches_view_by_itself`, `aim_intent_dated_to_the_shown_step` (repris), cinq scénarios `camera_scenario_*` | `code-de-jeu-camera` | T-JEU-14, T-JEU-15, brevets |
| `save_load_migrates_before_the_world`, `save_queue_keeps_order_per_slot`, `save_menu_pauses_the_game_track`, `save_photo_is_one_step` et `save_written_atomically` (repris) | `code-de-jeu-sauvegarde` | EX-23 |
| `generated_skeleton_copies_unchanged_fields`, `migration_marked_for_review_is_refused`, `save_golden_files_open_current` (repris) | `code-de-jeu-sauvegarde-migrations` | EX-24, DEC-353 |
| `xag107_every_input_command_remaps`, `xag107_invert_each_stick`, `xag107_toggle_replaces_hold`, `xag107_sensitivity_range`, `player_rows_survive_a_map_update`, `player_rows_written_durably` | `code-de-jeu-entrees` | EX-26, EX-33, T-JEU-12 |
| `swap_never_loses_or_duplicates_under_replay`, `unknown_item_definition_is_kept` | `code-de-jeu-inventaire` | T-JEU-20 |
| `solo_equals_two_linked_tracks_with_abilities_and_movement`, `periodic_effect_replays_after_correction`, `stable_attribute_costs_nothing` | `code-de-jeu-capacites` | EX-31, T-JEU-21, T-JEU-22 |
| `dialogue_invalid_reference_found_at_load`, `dialogue_pseudo_locale_covers_every_line` | `code-de-jeu-dialogues` | T-JEU-24 |
| `quest_costs_nothing_without_event`, `quest_progress_saved_and_replayed` | `code-de-jeu-quetes` | EX-30, T-JEU-24 |
| `same_input_same_world`, `script_checkpoint_mismatch_reported` (repris) | `code-de-jeu-exemple` | T-JEU-16, T-JEU-25 |
| `editor_game_panel_calls_only_commands` | `code-de-jeu-editeur` | règle n°3 |

### 12.4 Ce que chaque banc principal fixe

| Banc | Commande | Scène ou charge | Ce qu'il publie | Réglages qu'il fixe |
|------|----------|-----------------|-----------------|---------------------|
| `bench/iteration-code-de-jeu` | `t3dd bench run iteration-code-de-jeu` | `examples/p7-jeu` ; trois scénarios : corps d'un système, système ajouté, champ ajouté à un composant | médiane, 95e centile, durée de chaque étape (compilation, liaison, attente, photo, application, installation) ; machine, commande, commit | `code_reload.host_shape` ; seuils du §12.1 |
| `prep-recharge-code` | idem, sans moteur : un programme Rust de banc avec `subsecond` 0.7.10 et 0.8.0-alpha.4, et une bibliothèque dynamique | 1, 4, 16 crates | délai, réussite, état gardé | forme de l'hôte ; dossier de la crate-frontière (DEC-359) |
| `prep-sentinelle` | `t3dd bench run prep-sentinelle` | 10² et 10³ systèmes vides ; un système qui boucle | surcoût par pas (médiane, 99e centile), retard de détection, piles lues ou non | `game.watch.period_ms`, `warn_steps`, `suspend_steps`, `stop_ms` |
| `prep-mods-moteurs` | `t3dd bench run prep-mods-moteurs` | un mod type (`examples/p7-mod`) sur 10² et 10³ lignes ; Cranelift, Pulley, Wasmi | temps par pas, taille, instance neuve, carburant contre époque | `mods.interpreter`, `mods.caps.default_fuel_per_step`, `max_fuel_per_step` |
| `prep-mods-appel` | idem | lots de 1, 16, 256, 4 096 lignes | coût d'entrée et de sortie par appel | `mods.fuel.per_host_op`, `per_copied_byte_quarter` |
| `prep-mods-determinisme` | idem | mêmes entrées sur deux moteurs, NaN et SIMD canoniques ou non | sorties bit à bit, carburant consommé, coût de la canonicalisation | `mods.nan_canonical`, `mods.memory_init_cow` |
| `prep-sauvegarde-fond` | `t3dd bench run prep-sauvegarde-fond` | 10⁴ et 10⁶ entités `saved` ; écriture de fond contre écriture synchrone ; coupure simulée | 99e et 99,9e centiles du temps d'image, durée de la photo, reprise | `scene.save_game.photo_budget_fraction` (lu, pas déclaré ici) |
| `prep-camera-collision` | `t3dd bench run prep-camera-collision` | 1, 16, 64 caméras ; cinq scénarios | durée des requêtes, saccade d'angle, inversions | `camera.probe.*`, `camera.default_halflife_s` |
| `bench/code-de-jeu-minuteries` | idem | 10², 10⁴, 10⁶ minuteries ; 0, 1, 10 % d'échéances | coût par pas, mémoire | `game.timer.capacity`, `max_fired_per_step` |

Toute fiche suit `docs/regles/gabarits/banc.md` ; tout chiffre porte machine, commande et commit ;
Windows, Linux, iOS, Android et consoles sont « conçus sans être mesurés » tant que la machine manque
(DEC-148).

**Exemple exécutable** : `examples/p7-jeu` (le gabarit de projet de jeu du brief) : un petit jeu en Rust,
modifié à chaud pendant qu'il tourne, avec les mécaniques prises par défaut et les exemples éteints.
**Poids dans un jeu livré** : la commande de production de 023 publie la taille avec et sans chaque
module de ce design (`bench/build-application`).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | Coût | Ce qui le lève |
|-------|------|----------------|
| écart à T-JEU-2 (« aucune crate-frontière nouvelle si le correctif gagne ») pour tenir T-JEU-6 (« échange entre deux pas ») : la crate-frontière `t3dd_code_patch_bridge` | un appel `unsafe` à nous, en développement seulement | **accordé par DEC-359** |
| le point d'arrêt dans le code natif n'est pas une commande (§9 de la partie 013) | une action de débogage reste au débogueur de la plateforme | aucun : le débogueur natif est l'outil de la plateforme ; remonté ici |
| iPhone en développement : seulement les systèmes qui tiennent dans l'interface des mods (DEC-353) | le reste se recharge par les données seules | banc `prep-recharge-appareil` |
| l'inventaire n'a pas d'état de l'art sourcé (études `002-…` §4.4, `005-…` §9.5) | forme tirée de nos designs | dit ici ; DEC-313 relancé au lot `code-de-jeu-inventaire` |
| le convertisseur Yarn attend la lecture de la licence du langage | aucun pour le jeu | lecture au lot `code-de-jeu-dialogues` |
| le nuage d'iCloud et de Steam ne sont pas écrits en code | sauvegarde locale seule sur ces plateformes, nuage de Steam par configuration | lots à venir après lecture |
| l'étage 3 de la sentinelle sans module `crash` écrit un rapport sans piles | rapport moins riche | prendre `crash` (023, par défaut dans un jeu livré) |
| le module `ar` (T-XR-8, DEC-182) n'est pas conçu ici | aucun pour le jeu ; un usage hors jeu attend | un design des usages hors jeu, ou un lot de P8 ; rien de ce design ne le bloque |
| l'ordre des systèmes au hasard, en option de test (étude `005-…` §9.3) | une dépendance cachée entre systèmes n'est pas cherchée par ce design | proposé à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` pour son prochain lot d'essais |

### 13.2 Risques

| Risque | Moyen de le lever |
|--------|-------------------|
| `subsecond` ne tient pas un jeu en plusieurs crates ; l'hôte monolithique se heurte à des chemins `#[path]` ou des macros de chemin de crate | banc `prep-recharge-code` ; repli : relance avec état gardé pour tout changement (plus lente, toujours juste) |
| le mode des espaces de travail de `subsecond` 0.8 plante sous Windows MSVC (ticket 6099) | rester sur 0.7.10 et l'hôte monolithique jusqu'au banc vert sur Windows |
| Pulley trop lent pour un mod type à 120 pas par seconde | Wasmi 2 sur ces cibles (DEC-361), Pulley en repli ; banc `prep-mods-moteurs` ; `predicted = false` pour les mods coûteux |
| carburant inégal entre Cranelift, Pulley et Wasmi | l'autorité décide de l'arrêt (partie 010, §3.31) : la justesse ne dépend pas de l'égalité |
| la canonicalisation des NaN double le coût des mods à virgule flottante | `prep-mods-determinisme` ; réglage `mods.nan_canonical` au projet si le jeu n'est pas en réseau |
| Wasmtime publie une majeure par mois, avec des avis | version fixée, montée par lot nommé après `advisories` |
| coût d'un mod prédit multiplié par la profondeur du retour en arrière | `predicted = false` par mod ; coût publié par `mods.status` |
| rapport de la sentinelle : lecture des piles sous macOS arm64 hors plantage non vérifiée (étude `005-…` §15) | `prep-sentinelle` ; repli : rapport sans piles |

### 13.3 Questions pour le mainteneur

Aucune ouverte. Les quatre questions de la première version sont tranchées :

| Question | Réponse | Où le design la tient |
|----------|---------|-----------------------|
| correctif du code entre deux pas | DEC-359 : crate-frontière minimale `t3dd_code_patch_bridge`, après le banc, avec son dossier DEC-083 ; écart à T-JEU-2 accordé | partie 009, §3.15 ; §10 ci-dessus |
| interpréteur des mods | DEC-361 : Wasmi 2 sur les cibles sans compilation à la volée ; composant WIT gardé, ABI canonique réduite sur Wasmi ; Pulley en repli ; carburant seul | partie 010, §3.31, §3.34 |
| mods dans les mondes qui prédisent | DEC-359 : actifs par défaut (`predicted = true`) | partie 010, §3.33 |
| `dioxus-devtools` | DEC-359 : dépendance de développement, jamais dans le jeu livré | §10 ci-dessus |

### 13.4 Ce qui n'a pas pu être vérifié

- **`connect_subsecond` applique-t-il la table à la réception ?** Déduit de sa description (« implémente
  le protocole ») ; non lu dans le source. Sans effet sur le choix : DEC-359 prend la crate-frontière,
  qui applique la table au lot de service quoi que fasse `connect_subsecond`.
- **Le carburant de Pulley égale-t-il celui de Cranelift ?** Non lu ; mesuré par
  `prep-mods-determinisme`. La justesse n'en dépend pas (l'autorité décide de l'arrêt).
- **Wasmi 2 et le modèle de composants** : non pris en charge et non prévu (DEC-361) ; l'ABI canonique
  réduite est à confirmer par `prep-mods-moteurs` sur le mod type.
- **Les chiffres tiers** (instance à 0,02 ms, carburant +31 %, Pulley 10 ou 29 fois, coûts d'appel de 27
  à 670 ns) viennent d'autres machines et d'autres charges : aucun n'est une mesure de ce moteur.
- **Le détecteur de blocage d'Unreal** (éteint par défaut, 5 s au moins) : lu dans un billet de seconde
  main (étude `005-…` §7.1), pas dans le source 5.8.
- **La lecture des piles d'un autre fil sous macOS arm64 hors plantage** : crates candidates non
  essayées (étude `005-…` §15).
- **Les licences des chaînes entières** de `wasmtime` (options retenues), `dioxus-devtools`,
  `wit-component` : à résoudre par `cargo deny` au lot ; la licence du langage Yarn : non lue.
- **US 11,468,626 B2** : page sans réponse ; la voie retenue n'emploie aucune zone d'écran et ne dépend
  pas de son texte.
- **Les règles des consoles et la règle 2.5.2 d'Apple** : non lues dans leur texte officiel (études
  `002-…` §12 et `005-…` §15) ; aucun code chargé sur un appareil iOS dans un jeu livré.

### 13.5 Ce que le brief demande à la fin de P7, et le lot qui le livre

| « Terminé quand » du brief | Part de ce design | Lot |
|----------------------------|-------------------|-----|
| les trois designs `VALIDÉ` | ce design couvre `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` et `mecaniques-de-jeu.md` ; `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` est 023 | — (porte du mainteneur) |
| l'exemple de jeu modifié à chaud sans redémarrage ; délai publié | `bench/iteration-code-de-jeu` | `code-de-jeu-exemple` |
| un test montre qu'une erreur du code de jeu est contenue | panique suspendue (existant), sentinelle, mod arrêté seul | `code-de-jeu-sentinelle`, `code-de-jeu-mods-hote` |
| la demande d'ajout à Trillion3D rédigée | `docs/references/demande-trillion3d-module-de-jeu.md` depuis le catalogue | `code-de-jeu-socle-module` |
| ni C++ ni script visuel dans le dépôt | aucun langage embarqué, conditions en données typées | tous (contrôle `languages` de la conformité) |
| C-1, C-2, C-3, C-6, C-8, C-9 mesurés, code de jeu chargé | §12.1 | `code-de-jeu-exemple` |

Les éléments du brief qui ne relèvent pas de ce design (application macOS produite, binaire sans symboles
ni chemins) sont à 023.

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux lots ne possèdent jamais le même
fichier. Abréviations : `G/` = `crates/t3dd_game/`, `H/` = `crates/t3dd_hot_reload/`, `W/` =
`crates/t3dd_wasm_host/`, `M/` = `crates/t3dd_mod_guest/`, `K/` = `crates/t3dd_code_patch_bridge/`, `C/` =
`crates/t3dd_camera/`, `S/` = `crates/t3dd_save/`, `I/` = `crates/t3dd_inventory/`, `A/` =
`crates/t3dd_ability/`, `D/` = `crates/t3dd_dialogue/`, `Q/` = `crates/t3dd_quest/`.

**Les coutures** : un lot n'écrit dans les fichiers d'un autre que les lignes nommées ici, dites à son
départ.

| Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
|---------|-----------------------|-----------------------|
| modules de la crate | `G/src/lib.rs`, `W/src/lib.rs`, `S/src/lib.rs` (premier lot de la crate) | la ligne `mod` de ses modules |
| réglages et commandes de `game` | `G/src/settings/mod.rs`, `G/src/commands/mod.rs` (`code-de-jeu-socle-module`) | la ligne `mod` ; ses réglages et commandes dans ses fichiers neufs |
| crates du dépôt | `tools/crates.tsv` | la ligne de sa crate neuve, ou la description mise à jour |
| dépendances communes | `Cargo.toml` racine | la ligne de sa dépendance (version fixée) |
| gabarit de projet de jeu | `crates/t3dd_project/src/generate.rs` (P1) | une ligne d'appel (gabarit `clippy.toml` et `forbid`, `code-de-jeu-socle-module` ; hôte de développement, `code-de-jeu-rechargement-correctif`) |
| option `hot` de `#[system]` (D-1) | `crates/t3dd_ecs_macros/src/system.rs`, `crates/t3dd_ecs/src/stage/support.rs`, `crates/t3dd_ecs/Cargo.toml` (P1) | l'appel du corps par `hot_call` sous l'option ; la fonction `hot_call` ; l'option et sa dépendance (`code-de-jeu-rechargement-correctif`) |
| cases de veille (D-2) | `crates/t3dd_tasks/src/graph/run.rs`, `crates/t3dd_tasks/src/participant/scheduler.rs` (P1) ; `crates/t3dd_ecs/src/stage/decl.rs` (P1) | deux écritures par lot ; `watch_slots`, `suspend_node` ; le drapeau `SystemDecl::long_running` (`code-de-jeu-sentinelle`) |
| attribut `device_reload` de `#[system]` | `crates/t3dd_ecs_macros/src/system.rs` (P1) | la lecture de l'attribut et l'inscription du système dans la liste des systèmes compilables en WebAssembly (`code-de-jeu-rechargement-appareil`, après `code-de-jeu-rechargement-correctif` qui touche le même fichier) |
| dépendance de `t3dd_game` vers `t3dd_crash` | `G/Cargo.toml` (`code-de-jeu-socle-module`) | l'option `crash` et sa dépendance (`code-de-jeu-sentinelle`) |
| lignes orphelines du joueur et lien de profil (D-9) | `crates/t3dd_input/src/module.rs` (P2) | la garde des lignes orphelines ; `link_profile` (`code-de-jeu-entrees`) |
| manuel | `docs/help/en/game-code/*.md` | sa page, sous son titre |

| Lot | Contenu | Fichiers possédés | Lignes hors de ses fichiers (coutures) | Dépend de | Critère de fin |
|-----|---------|-------------------|----------------------------------------|-----------|----------------|
| `code-de-jeu-socle-module` | module `game` : manifeste, `MODULE`, jeu de réglages, codes, `GameError`, `game.fault.*`, `GameApiCatalog` et `game.api.export` ; gabarit de projet (`clippy.toml`, `forbid(unsafe_code)`) ; page du manuel ; le livrable de P7 `docs/references/demande-trillion3d-module-de-jeu.md` (DEC-055), écrit depuis le catalogue | `G/**` sauf les fichiers des autres lots ; `docs/help/en/game-code/overview.md` ; `docs/references/demande-trillion3d-module-de-jeu.md` | `tools/crates.tsv` (ligne de `t3dd_game`) ; `crates/t3dd_project/src/generate.rs` (une ligne) | design `VALIDÉ` | essais du lot ; `tools/check.sh` |
| `code-de-jeu-minuteries` | `GameTimerTable`, la roue, `game.timers`, `StepTimers`, `ResumeKey`, `resume_key!`, `Resumes`, observateur de mort ; `game.timer.*` ; `bench/code-de-jeu-minuteries` | `G/src/timers/**`, `G/src/resume/**`, `G/src/commands/timers.rs`, `bench/code-de-jeu-minuteries/**` | `G/src/lib.rs`, `G/src/commands/mod.rs` | `code-de-jeu-socle-module` | essais du lot ; banc publié |
| `code-de-jeu-modeles-construction` | `ModelSpawner`, `PendingInstance`, `ConstructionDepth`, phase `construction`, `game.instance.create`, `game.model.list` ; chemin livré par l'asset `model` après D-8 | `G/src/models/**`, `G/src/construction/**`, `G/src/commands/models.rs`, `bench/code-de-jeu-modeles/**` | idem | `code-de-jeu-socle-module` ; D-8 tenue pour le chemin livré | essais du lot |
| `code-de-jeu-travaux-services` | `GameJobs`, `PlayerScoped`, `game.service.list`, `game.job.*`, `game.player.profile.*`, audit des contrats | `G/src/jobs/**`, `G/src/services/**`, `G/src/contracts/**`, `G/src/commands/{jobs,services,players}.rs` | idem | `code-de-jeu-socle-module` ; D-9 (lien) tenue | essais du lot |
| `code-de-jeu-conditions-intentions` | `ConditionProgram`, sources et prédicats, `IntentMemory`, `game.condition.check`, `bench/code-de-jeu-conditions` | `G/src/condition/**`, `G/src/intent/**`, `G/src/commands/conditions.rs`, `bench/code-de-jeu-conditions/**` | idem | `code-de-jeu-socle-module` | essais du lot ; C-2 |
| `code-de-jeu-sentinelle` | `SystemWatch`, trois étages, `game.watch.status` ; cases de veille (D-2) ; appel de `report_hang` (D-3) ; `prep-sentinelle` | `G/src/watch/**`, `G/src/commands/watch.rs`, `bench/prep-sentinelle/**` | `crates/t3dd_tasks/src/graph/run.rs`, `crates/t3dd_tasks/src/participant/scheduler.rs`, `crates/t3dd_ecs/src/stage/decl.rs` (D-2) ; `G/Cargo.toml` (option `crash`) ; précision écrite au texte d'`ordonnanceur.md` §3.24 | `code-de-jeu-socle-module` ; lot `jeu-livre-plantage` de 023 fusionné (D-3) | essais du lot ; banc publié |
| `code-de-jeu-rechargement-correctif` | module `code_reload` : `CodeReloader`, réception et garde de la table, contrôle de disposition, retour sur faute, `code_reload.*`, hôte monolithique ; option `hot` (D-1) ; `K/**` (DEC-359) ; `bench/iteration-code-de-jeu` (scénarios corps et système) | `H/**` sauf `H/src/restart/**`, `H/src/device/**` ; `K/**` | `crates/t3dd_ecs_macros/src/system.rs`, `crates/t3dd_ecs/src/stage/support.rs`, `crates/t3dd_ecs/Cargo.toml` (D-1) ; `crates/t3dd_project/src/generate.rs` (une ligne) ; `Cargo.toml` racine (`subsecond`, `dioxus-devtools`) ; `tools/crates.tsv` ; `tools/frontieres-autorisees.txt` (écrit par l'agent qui conduit, DEC-086) | `code-de-jeu-socle-module` ; `prep-recharge-code` publié ; dossier DEC-086 fait | `patch_applies_between_two_steps` ; délai publié |
| `code-de-jeu-rechargement-relance` | `RestartSnapshot`, chemin 2 bis, `prep-etat-recharge` | `H/src/restart/**`, `bench/prep-etat-recharge/**` | `H/src/lib.rs` (une ligne) | `code-de-jeu-rechargement-correctif` | `restart_keeps_every_saved_field` ; banc publié |
| `code-de-jeu-mods-hote` | module `mods` : `IsolatedRuntime`, validation, manifeste, `ModHost`, appel par pas, carburant, plafonds, époque, arrêt, droits, cache, `mods.*` ; bancs `prep-mods-*` | `W/**` sauf `W/src/interface/**` ; `bench/prep-mods-moteurs/**`, `bench/prep-mods-appel/**`, `bench/prep-mods-determinisme/**` | `Cargo.toml` racine (`wasmtime =51.0.2`, `wasmparser`, `wasmi`) ; `tools/crates.tsv` | `code-de-jeu-socle-module` | essais du lot ; bancs publiés |
| `code-de-jeu-mods-invite` | `t3dd_mod_guest`, `mods.interface.generate`, un mod d'exemple | `M/**`, `W/src/interface/**`, `examples/p7-mod/**` | `W/src/lib.rs` (une ligne) ; `Cargo.toml` racine (`wit-bindgen`, `wit-component`) ; `tools/crates.tsv` | `code-de-jeu-mods-hote` | `guest_example_round_trips` |
| `code-de-jeu-rechargement-appareil` | `#[system(device_reload)]`, compilation et poussée en WebAssembly, `prep-recharge-appareil` | `H/src/device/**`, `bench/prep-recharge-appareil/**` | `H/src/lib.rs` (une ligne) ; `crates/t3dd_ecs_macros/src/system.rs` (attribut `device_reload`) | `code-de-jeu-rechargement-correctif`, `code-de-jeu-mods-invite` | `device_system_runs_through_mod_host` (conçu sans appareil : essai sur le bureau sous Wasmi 2) |
| `code-de-jeu-camera` | `t3dd_camera` : `CameraRig`, couches, ressort, présentation tardive, sonde en lots, `camera.*`, cinq scénarios, `prep-camera-collision` | `C/**`, `bench/prep-camera-collision/**` | `tools/crates.tsv` | `code-de-jeu-socle-module` ; requêtes en lots de 027 | essais du lot ; banc publié |
| `code-de-jeu-sauvegarde` | `t3dd_save` : emplacements, en-tête `[save]` (D-5), lecture qui migre, file par emplacement, vignette, stockage local, `save.*` sauf les commandes d'outil, `prep-sauvegarde-fond` | `S/**` sauf `S/src/migration_tool/**` ; `bench/prep-sauvegarde-fond/**` | `tools/crates.tsv` ; précision écrite au texte de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.6 (D-5) | `code-de-jeu-socle-module` | essais du lot ; banc publié |
| `code-de-jeu-sauvegarde-migrations` | instantané des schémas, `save.migration.generate`, `save.migration.check`, `save.golden.generate`, `prep-migration-sauvegarde` | `S/src/migration_tool/**`, `bench/prep-migration-sauvegarde/**` | `S/src/lib.rs` (une ligne) | `code-de-jeu-sauvegarde` | essais du lot |
| `code-de-jeu-entrees` | essais XAG 107, cartes d'exemple, lignes orphelines et lien de profil (D-9) | `examples/p7-jeu/maps/**`, `crates/t3dd_input/tests/xag107.rs` (neuf) | `crates/t3dd_input/src/module.rs` (D-9) ; précision écrite au texte de `presentation.md` §3.10 | `code-de-jeu-travaux-services` | essais du lot |
| `code-de-jeu-inventaire` | `t3dd_inventory`, `inventory.*`, exemples, `bench/code-de-jeu-inventaire` | `I/**`, `bench/code-de-jeu-inventaire/**`, `examples/p7-jeu/inventory/**` | `tools/crates.tsv` | `code-de-jeu-conditions-intentions` ; `code-de-jeu-capacites` pour l'option `ability` | essais du lot |
| `code-de-jeu-capacites` | `t3dd_ability` : attributs, étages, pile, effets par minuteries, étiquettes, capacités, `ability.*`, `prep-effets-jeu` | `A/**`, `bench/prep-effets-jeu/**`, `examples/p7-jeu/abilities/**` | `tools/crates.tsv` | `code-de-jeu-minuteries`, `code-de-jeu-conditions-intentions` | essais du lot ; banc publié |
| `code-de-jeu-dialogues` | `t3dd_dialogue`, `dialogue.*`, convertisseur Yarn sous option (après lecture de licence) | `D/**`, `examples/p7-jeu/dialogue/**` | `tools/crates.tsv` | `code-de-jeu-conditions-intentions` | essais du lot |
| `code-de-jeu-quetes` | `t3dd_quest`, `quest.*`, `bench/code-de-jeu-quetes` | `Q/**`, `bench/code-de-jeu-quetes/**`, `examples/p7-jeu/quests/**` | `tools/crates.tsv` | `code-de-jeu-conditions-intentions`, `code-de-jeu-dialogues` (option `dialogue`) | essais du lot |
| `code-de-jeu-exemple` | `examples/p7-jeu` (gabarit de jeu), contrôleur d'exemple, scripts de test, `prep-rejeu-jeu`, `bench/iteration-code-de-jeu` (scénario complet), `bench/code-de-jeu-appels` | `examples/p7-jeu/**` sauf les sous-dossiers des autres lots ; `bench/prep-rejeu-jeu/**`, `bench/iteration-code-de-jeu/**`, `bench/code-de-jeu-appels/**` | — | tous les lots de modules pris par défaut | délai publié ; « solo égale deux pistes » vert |
| `code-de-jeu-editeur` | panneau « Jeu » et ses onglets | fichiers neufs de `crates/t3dd_editor/src/game_panel/**` | `crates/t3dd_editor/src/lib.rs` (une ligne `mod`) | `code-de-jeu-socle-module`, `code-de-jeu-rechargement-correctif`, `code-de-jeu-mods-hote`, `code-de-jeu-sauvegarde` | `editor_game_panel_calls_only_commands` |

**Le graphe des dépendances entre lots**, sans les bancs préparatoires :

| Lot | Attend la fusion de |
|-----|---------------------|
| `code-de-jeu-socle-module` | — |
| `-minuteries`, `-conditions-intentions`, `-modeles-construction`, `-travaux-services`, `-mods-hote`, `-camera`, `-sauvegarde` | `-socle-module` |
| `-sentinelle` | `-socle-module` ; `jeu-livre-plantage` (023) |
| `-rechargement-correctif` | `-socle-module` ; banc `prep-recharge-code` ; dossier DEC-086 de la crate-frontière |
| `-rechargement-relance` | `-rechargement-correctif` |
| `-mods-invite` | `-mods-hote` |
| `-rechargement-appareil` | `-rechargement-correctif`, `-mods-invite` |
| `-sauvegarde-migrations` | `-sauvegarde` |
| `-entrees` | `-travaux-services` |
| `-capacites` | `-minuteries`, `-conditions-intentions` |
| `-inventaire` | `-conditions-intentions` (et `-capacites` pour l'option `ability`) |
| `-dialogues` | `-conditions-intentions` |
| `-quetes` | `-conditions-intentions`, `-dialogues` |
| `-exemple` | les lots des modules pris par défaut (`-socle-module`, `-minuteries`, `-camera`, `-sauvegarde`, `-entrees`) |
| `-editeur` | `-socle-module`, `-rechargement-correctif`, `-mods-hote`, `-sauvegarde` |

Chaque lot porte la relecture complète puis la conformité avant sa fusion (DEC-078) ; chaque lot qui écrit
un algorithme refait la recherche de l'état de l'art à son départ (DEC-313) et l'écrit au texte de ce
design, à sa place.

**Ordre conseillé** : `code-de-jeu-socle-module` ; puis en parallèle `-minuteries`, `-conditions-intentions`,
`-modeles-construction`, `-travaux-services`, `-mods-hote`, `-camera`, `-sauvegarde` ; puis `-sentinelle`,
`-rechargement-correctif` (après son banc et le dossier de sa crate-frontière), les mécaniques éteintes, `-mods-invite` ; enfin
`-rechargement-relance`, `-rechargement-appareil`, `-sauvegarde-migrations`, `-entrees`, `-exemple`,
`-editeur`.
