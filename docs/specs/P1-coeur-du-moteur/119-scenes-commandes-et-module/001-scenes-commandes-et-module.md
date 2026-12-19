# 119 — `scene-L7`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : commandes (dont scene.get_fingerprint, DEC-136), réglages, module (dont la liste ModulesNo

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `scene-L7`
- **Contenu** : commandes (dont `scene.get_fingerprint`, DEC-136), réglages, module (dont la liste `ModulesNotHosted` tirée de l'annuaire, DEC-136), refus de `scene.open` et des éditions vers une paire en marche (`scene.pair_running`, DEC-136), démonstration, test de fin, référence du format ; seconde passe : quatre réglages neufs, commandes de `scene-L10` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `field_state_reports_mixed`, `override_apply_requires_level`, `override_remove_requires_target` ; **`006-scenes-et-sauvegarde` A17.8** : les commandes `scene.diff`, `scene.projection.diff`, `scene.validate` et le réglage `scene.diff.max_entries` sur les fonctions de L8, remarques de la résolution dans `scene.validate`, textes du document marqués `untrusted`, `diff::codes::ALL` dans `signals_have_a_channel` ; **`006-scenes-et-sauvegarde` A18.10** : `WorldIds::id_of` lit l'identité par `World::stable_id_of` (exception de fichier `src/diff/projection.rs`) ; **DEC-236 (`006-scenes-et-sauvegarde` A19)** : `SceneDocumentSettings` est déclaré par `levee-scene` ; ce lot l'**inscrit** par l'étape `declare` du module (`core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 3 : jamais par la façade) et n'y ajoute que les réglages que son code lit (dont `scene.diff.max_entries`), dans son fichier du module `src/settings/` ; **il pousse `scene.documents.compact_dead_factor` dans chaque document ouvert et créé** (`006-scenes-et-sauvegarde` A19.9 (g)) ; **s'ajoute (conformité finale de `scene-L4`, 2026-12-08 ; `006-scenes-et-sauvegarde` A27.10 (c) et (l))** : l'ouverture des compositions par le chargement lui-même (le travail reçoit les textes de ses sources), le catalogue au nœud S2, la création et la relance d'une piste, `scene.load.max_concurrent`, la lecture du fichier par une tâche ; `scene.projection.add` et `scene.projection.remove` en commandes ; l'essai `wrong_track_refused`
- **Fichiers possédés** : `src/commands/**`, son fichier du module `src/settings/` (le module est à `levee-scene`), `src/module.rs`, `tests/end_to_end.rs`, `docs/manual/scene-format.md`, les lignes de `crates/t3dd_scene/Cargo.toml` qu'emploie son code (`006-scenes-et-sauvegarde` A3.2, DEC-234), `examples/p1-simulation/src/scene_demo/**`, `examples/p1-simulation/scenes/**` (coquilles de `core-L7b`)
- **Dépend de** : `scene-L3` à `L6` ; `reglages-L4b`, `commandes-L2` ; `core-L6`, `core-L7b` ; `scene-L10` (seconde passe) ; `levee-scene` ; `arret-garde-travail` et `frame-service-par-piste` (`006-scenes-et-sauvegarde` A22.11 et A22.12 : la scène dit son travail non enregistré, ferme ses modifications par la règle à deux barrières, sert l'instantané de chaque piste)
- **Critère de fin** : C-8, C-9, `signals_have_a_channel`, `document_required_when_ambiguous`, **`save_reload_gives_same_world`** ; `pair_projection_held_until_pause`, `scene_schema_validates_golden_files` ; `scene_says_its_unsaved_work`, `scene_edits_refused_while_its_keeper_is_taken`, `edit_on_another_track_never_slips_past_the_stop`, `keeper_snapshots_every_edit_track`, `edit_racing_the_close_is_in_its_track_snapshot`, `reload_backup_refused_while_closed`, `a_failed_save_leaves_the_document_modified`, `a_stale_snapshot_request_is_ignored`
- **Tests et bancs portés** : `tests/end_to_end.rs`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
