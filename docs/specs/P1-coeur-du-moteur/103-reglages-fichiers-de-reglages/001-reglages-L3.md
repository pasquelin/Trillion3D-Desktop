# 103 — `reglages-L3`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : fichiers de réglages ; seconde passe : partagé ou local, file::merge3, ligne #:schema, TOM

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/041-lots-reglages-md-14.md`

- **Id** : `reglages-L3`
- **Contenu** : fichiers de réglages ; seconde passe : partagé ou local, `file::merge3`, ligne `#:schema`, TOML 1.0 ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : fichiers par `StorageBackend` ; `user_profile_file_round_trips`, `settings_round_trip_on_memory_storage`
- **Fichiers possédés** : `src/file/**`, `tests/files_*`
- **Dépend de** : `reglages-L1` ; `ecs-L1` ; `prep-reglages-formats` (reçu) ; `commandes-L1` (`StorageBackend`, troisième passe)
- **Critère de fin** : cinq tests de lecture, d'édition, de migration
- **Tests et bancs portés** : `tests/files_*`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
