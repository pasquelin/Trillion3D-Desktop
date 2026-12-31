# 103 — `reglages-L3`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : fichiers de réglages ; seconde passe : partagé ou local, file::merge3, ligne #:schema, TOM

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `reglages-L3`
- **Contenu** : fichiers de réglages ; seconde passe : partagé ou local, `file::merge3`, ligne `#:schema`, TOML 1.0 ; **troisième passe (demandes d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)** : fichiers par `StorageBackend` ; `user_profile_file_round_trips`, `settings_round_trip_on_memory_storage`
- **Fichiers possédés** : `src/file/**`, `tests/files_*`
- **Dépend de** : `reglages-L1` ; `ecs-L1` ; `prep-reglages-formats` (reçu) ; `commandes-L1` (`StorageBackend`, troisième passe)
- **Critère de fin** : cinq tests de lecture, d'édition, de migration
- **Tests et bancs portés** : `tests/files_*`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
