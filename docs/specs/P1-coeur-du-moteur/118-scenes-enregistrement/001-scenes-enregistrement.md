# 118 — `scene-L6`

- **Famille** : P1
- **État** : FUSIONNÉ le 2026-12-18
- **Ce que c'est** : enregistrement ; troisième passe (demandes d'004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md, 006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md, 007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md, 001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md) 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `scene-L6`
- **Contenu** : enregistrement ; **troisième passe (demandes d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)** : fichiers `src/save/**` ; lecture et écriture par `StorageBackend` ; `migration_same_from_file_and_memory`, `save_photo_is_one_step`, `save_written_atomically`, `play_snapshot_is_current_state`, `selection_never_written`, `heavy_inline_refused_at_save`, `scene_round_trip_on_memory_storage`
- **Fichiers possédés** : `src/save/**`, `tests/save.rs`
- **Dépend de** : `scene-L1`, `L2`, `L4` ; `commandes-L1`
- **Critère de fin** : B7 ; aller-retour ; quatre `scene_*` ; `reload_*`, `save_as_*` ; seconde passe : `save_migrates_only_touched_objects`
- **Tests et bancs portés** : `tests/save.rs`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
