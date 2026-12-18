# scene — 14. Découpage en lots
Index : [scene.md](001-scene-sommaire-et-validation.md)

## 14. Découpage en lots

Les noms de lots des autres designs sont ceux de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1. **Aucun lot de ce
design n'écrit `[workspace.dependencies]`, et l'agent qui conduit non plus** : les clés de ce
design sont écrites une seule fois par la passe `core-L0b` de `core.md`, après les sept
validations, qui recopie le §10, fixé par la mesure de `prep-scene-formats` (§12) :

| Clé | Version | Options | Règle qui la fixe |
|-----|---------|---------|-------------------|
| `toml_parser` | `=1.1.5` (épinglée avec celle que `t3dd_settings` tire par `toml_edit`, contrat de `reglages.md` §3.11) | `default-features = false`, `std`, **`simd`** ; jamais `unsafe` | règles 1 et 7 |
| `toml_writer` | `=1.2.0` (épinglée de même) | défaut | — |
| `zmij` | 1.0.23 | défaut | règle 4 ; DEC-221 (les `f64`) |
| `ryu` | 1.0.23 | sans option | DEC-221 (les `f32` de scène) |
| `memchr` | 2.8.3 | défaut | règle 7 (`memmem`) |

`rustix` n'est pas une clé de ce design (règle 6 : `persist.sync` reste `full`). L0, qui déclare le manifeste, attend
donc `core-L0b`. `Cargo.lock` se raccorde à la fusion (DEC-082).

**Lot L0, le squelette** (comme `frame.md` §14 ; amendements 3 et 4, DEC-234, l'emportent sur ce paragraphe et le suivant : `state.rs` et le manifeste grandissent avec le code, les `mod.rs` sont vides, et deux lignes d'export de `lib.rs` reviennent à L1 et L7). Il possède le manifeste, `lib.rs` (qui déclare
tous les modules de §3.1) et `src/state.rs` (`EditedDocuments`, `SceneCatalog`, avec tous leurs
champs) ; il crée, **vides**, les `mod.rs` de chaque dossier et `src/module.rs`, avec, dans chacun,
la déclaration vide des types de champ que `state.rs` nomme (`DocumentSet` dans `document`,
`ProjectionMaps`, `TrackInbox` et `Outboxes` dans `project`, `SaveState` dans `save`, `DocumentIndex`
dans `index`…). **Dès L0 fusionné, chaque dossier, `mod.rs` compris, et `module.rs`
appartiennent au seul lot que la table nomme** ; L0 ne les touche plus, et aucun autre lot ne
touche `lib.rs` ni `state.rs`. Les tests d'intégration sont un fichier par lot sous
`crates/t3dd_scene/tests/`.

**Le manifeste, et sa seule exception.** L0 y déclare d'emblée toutes les dépendances du §10,
**sauf `t3dd_module`** : cette crate neuve de P1 n'existe qu'après `core-L6`, que L0 n'attend
pas. L7, qui dépend déjà de `core-L6` et seul emploie `t3dd_module` (le descripteur de module,
`src/module.rs`), **ajoute cette seule ligne** au manifeste de `t3dd_scene` : exception écrite à
« L0 seul propriétaire du manifeste » (même design, lots successifs, jamais en même temps).
Les deux autres crates neuves que le manifeste nomme, `t3dd_collections` et `t3dd_journal`, sont
attendues par L0 (`core-L4`, `core-L5`) ; il n'en nomme aucune autre (ni `t3dd_project`, ni
`t3dd_link`, ni `t3dd_settings_macros`, que `t3dd_settings` réexporte).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L0 squelette | manifeste (dont les hôtes du module, `server` compris, DEC-136), modules déclarés, états du module et types de champ vides | `crates/t3dd_scene/Cargo.toml`, `crates/t3dd_scene/src/lib.rs`, `crates/t3dd_scene/src/state.rs` | design validé ; `core-L1`, `core-L4`, `core-L5` (`t3dd_journal`), `ecs-L1`, `ecs-L3` ; `core-L0b` (clés `toml_parser`, `toml_writer`…) | `tools/check.sh` passe |
| L1 format et migration | lecteur (événements, traduction en événements de valeur, découpage en blocs par `memchr::memmem`, lecture bloc par bloc et jamais du document entier, commentaires, erreurs situées), écrivain canonique (objets dans l'ordre de la hiérarchie), nombres par `ryu` pour les `f32` et `zmij` pour les `f64` (DEC-221 ; forme du texte fixée par l'écrivain, test `float_text_shape_same_for_both_formatters` ; `nan` écrit par l'écrivain), `RecordSink`, `BlockValue`, pas de migration et leur registre, exemples, `scan_types` | `src/format/**`, `src/migrate/**`, `tests/format.rs`, `tests/migrate.rs` | L0 ; `ecs-L1`, `ecs-L2` (réflexion, `ReflectReader`) ; banc préparatoire `prep-scene-formats` mesuré ; **plus `prep-pistes`** (DEC-223 : le format des pistes est écrit au §3.20, L1 le code ; un défaut d'aller-retour que le banc trouverait se corrige ensuite, TM-S3 du §13) | tests « format » et « migration » de §12 |
| L2 document, identités, index | `ObjectRecord` (nombre de descendants compris), colonnes typées, blocs gardés, commentaires, révisions ; identités tirées et dérivées, `ObjectRef`, noms et chemins, clés d'ordre ; index des documents | `src/document/**`, `src/identity/**`, `src/index/**`, `tests/identity.rs` | L1 ; `ecs-L3` (colonnes détachées, `insert_reflected`) | tests « identités », « inconnues », `unknown_field_round_trips`, `returning_module_reads_kept_blocks`, `far_position_round_trips` |
| L3 compositions | instances, surcharges, variantes, inclusions, cycles, résolution, forme résolue, croissance du catalogue | `src/compose/**`, `tests/compose.rs` | L2 | tests « compositions », `catalog_grows_past_capacity` |
| L4 projection et chargement | cibles, cartes, projection initiale et incrémentale, réservation par tranches, groupes, travaux de fond en pas, nœud S4 (`apply_pending`), paquets vers les autres pistes par suite interne et leurs tampons recyclés, catalogue, création et relance d'une piste, annulation d'un chargement, mode jeu, retrait, estimation de la pointe ; DEC-136 : le nœud S4 applique ses lots avec l'origine `BatchOrigin::Service { owner: "scene" }` (`ecs.md` §3.8 : un retour en arrière ne revient jamais avant un chargement) ; chargement selon l'hôte (blocs d'un module de la liste `ModulesNotHosted` comptés, sans avertissement ; la liste reçue à la création du service, remplie par L7 : L4 ne dépend pas de `t3dd_module`) | `src/project/**`, `src/load/**`, `tests/project.rs` | L2 (L3 pour les instances) ; `ecs-L5` (`CreationBatch` ; `reserve_entities` est à `ecs-L3`, fusionné avant) ; `ordonnanceur-L4` (travaux de fond) ; `frame-L3` (lot de service, nœud S4) ; `commandes-L1` (suites internes) | tests « projection », `replay_two_tracks_same_documents_and_worlds`, `reserve_in_slices_under_budget`, `same_identities_any_composition`, `server_skips_client_only_modules_silently` ; C-2 au repos |
| L5 éditions et pas d'annulation | `Edit`, `plan`, `ChangeSet`, inverses, `UndoEntry` de scène, `DocumentAccess` de scène, révisions et attentes, gestes, annulation précise d'un pas de scène, éditions longues découpées, arène des pas ; la pile générique est livrée par `commandes.md` (point 10), pas par ce lot | `src/edit/**`, `tests/edit.rs` | L2, L4 (projection) ; `commandes-L1` (historique générique : `UndoEntry`, `StepSink`, `HistoryStore`) | tests « annulation et clients », `long_edit_is_sliced`, `gesture_edit_allocates_nothing`, `field_edit_allocates_one_step_box`, test de propriété |
| L6 enregistrement | instantanés par page, sérialisation en tâches, écriture des tranches par un seul `replace_files` (`commandes.md` §3.4.1), lecture de `persist::pending_write` à l'ouverture, tranches, `save_as`, relecture (`reload`, `changes.clear`), fichier changé sur le disque | `src/save/**`, `tests/save.rs` | L1, L2, L4 (remplacement au nœud S4) ; `commandes-L1` (`replace_files`, `pending_write`, point d'échec de test) | B7 ; tests d'aller-retour ; les quatre tests `scene_*` de §3.13 ; `reload_refuses_unsaved_and_clears_history`, `save_as_leaves_original_untouched` |
| L7 commandes, réglages, module, exemple | commandes de §9 (dont `scene.get_fingerprint`, DEC-136, et son test `document_fingerprint_is_stable`), sujets, signalements et leurs canaux, réglages déclarés, descripteur de module (dont, DEC-136, la liste `ModulesNotHosted` tirée de l'annuaire), condition de disponibilité de `scene.open` et des éditions sur une paire en marche (`scene.pair_running`, DEC-136), scène de l'exemple et son script, test de fin | `src/commands/**`, `src/settings/**`, `src/module.rs`, `tests/end_to_end.rs`, `docs/manual/scene-format.md` (référence du format, en anglais) ; la seule ligne `t3dd_module` du manifeste `crates/t3dd_scene/Cargo.toml` (exception écrite ci-dessus) ; dans l'exemple, seulement `examples/p1-simulation/src/scene_demo/**` et `examples/p1-simulation/scenes/**`, dont `core-L7`, propriétaire de l'exemple, crée les coquilles (`src/scene_demo/mod.rs` vide, avec sa fonction d'entrée, et `scenes/.gitkeep`) ; le manifeste et le `main.rs` de l'exemple sont à `core-L7`, qui y déclare d'emblée la dépendance à `t3dd_scene` et l'appel de `scene_demo` : L7 n'y touche pas | L3, L4, L5, L6 ; `reglages-L4`, `commandes-L2` ; `core-L6` (descripteur de module) ; `core-L7` (l'exemple et ses coquilles) ; `scene-L10` (seconde passe : l'ensemble de commandes de la fusion) | parité (C-8), couverture (C-9), `signals_have_a_channel`, `document_required_when_ambiguous`, `pair_load_refused_while_running`, `pair_edit_refused_while_running` (DEC-136), **`save_reload_gives_same_world`** (critère de fin de P1, §12) |
| L8 comparaison | `scene.diff`, `scene.projection.diff`, `scene.validate` | `src/diff/**`, `tests/diff.rs` | L2, L3 | tests de diff |
| L9 bancs annoncés | `bench/scene-document` (fiche, commande, résultats), par un agent de mesures ; `bench/cmp-scene-files` dès que les scènes de comparaison de P3 existent (sinon au chantier P3, et le rapport de P1 le dit) | `bench/scene-document/**`, `bench/cmp-scene-files/**` | L7 | B1 à B8 et B10 publiés ; B9 et B11 publiés ou reportés, dit |

| **L10 fusion** (seconde passe, DEC-143 : le lot de plus que la décision annonce) | `merge3` sur l'arbre de source, conflits rangés dans le document, repli sur la fusion de texte de git (par le programme `git` du système), commande `scene.merge` et ses deux commandes `scene.conflict.*` dans un ensemble de commandes à lui (`merge::commands::SET`), que le descripteur du module (L7) inscrit ; la fonction que le pilote de l'outil `t3dd` appelle | `src/merge/**`, `tests/merge.rs` | L1 (`format::syntax`), L2, L8 (`diff::tree`) ; L5 (pour `scene.conflict.set`, un pas d'édition) ; `commandes-L1` (déclarations, registre, enveloppe et codes, verbe `merge`) et `commandes-L2` (les macros `#[command_set]` et `#[command]`), puisque L10 écrit `scene.merge` et `scene.conflict.*` ; **plus `prep-scene-fusion`** (DEC-223 : les quatre cas du banc et ses deux seuils sont écrits au §3.19 et sont les tests de L10 ; TM-S1 du §13) | `merge3_random_against_oracle`, `merge3_disjoint_fields_clean`, `merge3_same_field_conflict_listed`, `merge3_moved_and_changed_clean`, `merge3_removed_and_changed_listed`, `merge3_version_split_migrated_in_host`, `merge3_output_is_canonical`, `merge_driver_falls_back_to_git_text`, `track_merged_by_target` ; la crate construite **sans** l'option `engine` compile et passe `tests/merge.rs` |

**Ce que la seconde passe ajoute aux autres lots** (aucun fichier partagé ; les fichiers restent
ceux de la table) :

| Lot | Contenu ajouté | Tests ajoutés au critère de fin |
|-----|----------------|---------------------------------|
| L0 | l'option Cargo `engine` (active par défaut) au manifeste : sans elle, seules les dépendances de `format::syntax`, `merge` et `diff::tree` restent ; `lib.rs` déclare `merge` | `tools/check.sh` passe avec et sans l'option |
| L1 | lecteur en deux étages, `format::syntax` sans monde ni réflexion ; écrivain TOML 1.0 ; directive `#:schema` ; temps en ticks dans l'exemple ; clés réservées gardées ; pistes, `meta`, `source_key`, `load` lus et réécrits ; fichiers d'or | `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output`, `golden_files_open_current`, `reserved_keys_round_trip_bytes`, `unknown_curve_kind_kept` ; tous en `cargo test`, sans Python ; la lecture par `tomllib` est jouée par l'étape `toml-1-0` de `core-LT7`, pas par ce lot |
| L2 | `AssetRef` dans les colonnes, chemin d'asset refusé et gardé ; clé de source dans l'enregistrement d'objet | `asset_path_refused`, `asset_ref_round_trips`, `source_key_found` |
| L3 | les sous-arbres et instances différés n'ouvrent pas leur source | `deferred_subtree_not_projected_until_added` (partie compositions) |
| L4 | projection partielle : `scene.projection.add {objects}`, `remove {objects}` ; `meta` jamais projetée | `deferred_subtree_not_projected_until_added`, `meta_never_projected` |
| L6 | `scene.save.migrate = touched` (texte d'origine des blocs anciens d'un objet non touché) ; chemin trop long refusé | `save_migrates_only_touched_objects` |
| L7 | condition « paire en marche » refaite au nœud 1 d'une piste cible, paquet retenu (R-a) ; `scene.schema.generate` ; signalements neufs ; réglages `scene.save.migrate`, `scene.file.schema_directive`, `scene.source_key.max_bytes`, `scene.merge.max_conflicts` ; inscription de l'ensemble de commandes de L10 ; marques `untrusted` ; `docs/manual/scene-format.md` (fusion, règle de découpage par zone) | `pair_projection_held_until_pause`, `scene_schema_validates_golden_files` ; parité, couverture ; dépend en plus de L10 |
| L8 | `diff::tree` (le parcours partagé avec L10), entrées sémantiques et chemins lisibles, forme `text` ; `scene.validate {check_canonical}` et la sorte `merge_conflict` | `diff_reports_moved_and_renamed`, `diff_text_form_is_stable` |
| L9 | `bench/scene-document` gagne la fusion de 10⁶ objets (B12) ; la partie « notre pilote » de `prep-scene-fusion` | publiés |

**Ce que la troisième passe ajoute à chaque lot** (aucun lot nouveau ; fichiers inchangés ; les
nouveaux formats vivent dans `src/format/**`, les sauvegardes dans `src/save/**`, créé par L6) :

| Lot | Contenu ajouté | Tests et bancs ajoutés au critère de fin |
|-----|----------------|------------------------------------------|
| L1 | formats `t3dd.cell_delta.v1` et `t3dd.save.v1` lus et écrits ; courbe `event` ; clés d'en-tête réservées `purpose` et `thumbnail` ; fichiers d'or des sauvegardes ; refus d'une sauvegarde plus récente | `cell_delta_round_trips`, `cell_delta_base_mismatch_kept`, `sound_track_event_curve_round_trips`, `effect_instance_round_trips_seed`, `thumbnail_key_round_trips`, `save_golden_files_open_current`, `save_newer_than_game_refused` ; dépend en plus de `ecs-L1` pour les genres `cell_key` et `text_key` (déjà une dépendance) |
| L2 | genre `text_key` vérifié dans un écran, chaîne littérale refusée ; chemin stable d'un élément | `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` |
| L4 | `project_cell`, projection pure d'une cellule | `cell_projection_is_pure` ; dépend en plus de `ecs-L5` pour `BatchOrigin::Cell` |
| L6 | `SourceTree::from_world_saved` ; photo et écriture d'une sauvegarde (`src/save/**`) ; instantané pour « Jouer » ; refus d'un tableau inline trop long ; lecture et écriture par `StorageBackend` (DEC-215, T-WEB-5, les deux chemins) | `scene_round_trip_on_memory_storage`, `migration_same_from_file_and_memory`, `save_photo_is_one_step`, `save_written_atomically`, `play_snapshot_is_current_state`, `selection_never_written`, `heavy_inline_refused_at_save` |
| L7 | `scene.override.apply`, `scene.override.remove` à cible obligatoire, `scene.object.field_state`, `scene.snapshot.write` ; réglages `scene.save_game.photo_budget_fraction`, `scene.field_state.max_objects`, `scene.inline_array.max_values` ; signalements neufs | `field_state_reports_mixed`, `override_apply_requires_level`, `override_remove_requires_target` ; parité, couverture |
| L9 | scénario « sauvegarde » de `bench/scene-document` (photo à 10⁴ et 10⁶ entités) | publié |

**Ce que DEC-223 ajoute** (2026-11-19 ; aucun lot nouveau, fichiers inchangés) : à L1, la courbe
d'une piste écrite en sous-table `[object.track.curve]` et lue aussi en table en ligne, les clés
`slope_in`, `slope_out` (valeur par seconde), `handle_in`, `handle_out` (`[part, valeur]`), tests
`track_curve_written_as_subtable`, `track_curve_inline_read`, `track_keys_round_trip_bits` (clés et
temps relus au bit près, ticks sur 24 h). L1 et L10 n'attendent plus aucun banc.

Bancs préparatoires neufs, **après la validation** (DEC-223 : aucun nouveau banc avant ; `prep-pistes`,
en cours, finit) et sans retenir aucun lot : `prep-scene-fusion` (partie `git merge-file` et
Mergiraf), `prep-pistes`, `prep-grande-maquette` (avec `ecs.md`) ; plus tard, quand une machine
les exécute : `prep-durable-plateforme` ; en P4 : `prep-cuisson-formats`. Leurs fiches sont dans
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (commit `5ba746a`), et les réponses de ce design à leurs
questions ouvertes sont au §12.

**Ordre.** L1 après L0. Après L1 : L2. Après L2 : L3 et L8, en parallèle. L4 après L2 et L3. Après
L4 : L5 et L6, en parallèle. L1 n'attend pas `prep-pistes` (DEC-223). L10 après L8, L5, `commandes-L1` et `commandes-L2` ; il n'attend pas `prep-scene-fusion` (DEC-223). L7 attend L3 à L6 et L10. L9 attend L7. Aucun fichier n'appartient à deux
lots. Le banc préparatoire `bench/prep-scene-formats` est écrit et mesuré **avant la porte**, hors
de ces lots.

