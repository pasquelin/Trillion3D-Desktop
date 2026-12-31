# 073 — `ecs-L8a`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : la part du stockage lue par les commandes : impl t3dd_command::WorldRead for StorageShare,

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ecs-L8a` (`004-monde-entites-et-composants` 26.1, 2026-11-27)
- **Contenu** : **la part du stockage lue par les commandes** : `impl t3dd_command::WorldRead for StorageShare`, à côté de celle de `World` ; `StorageReadView` n'est plus écrite ; aucun type de plus, aucune allocation ; **`004-monde-entites-et-composants` 28.2 et 28.3** (2026-11-27, relecture de `frame-L3`) : lire et écrire une ressource par sa clé (`World::resource_at`, `World::resource_mut_at`, `StorageShare::resource_read_at` ; les fonctions par type passent par elles), et `World::settings_changed_at` : rien de plus sur une lecture par type, aucune recherche par hachage sur une lecture par clé ; **précision du second tour de relecture** (2026-11-27) : `StorageShare::resource_write_at`, et les paramètres de ressource d'un système (`ResourceRead<T>`, `ResourceWrite<T>`) lisent et écrivent par la clé trouvée à leur plan
- **Fichiers possédés** : `crates/t3dd_ecs/src/resource/access.rs`, `crates/t3dd_ecs/tests/l8a_share_read.rs` (neuf) ; **exception** (relecture complète, 2026-11-27) : `src/resource/mod.rs` (le seul retrait de la méthode propre `StorageShare::with_resource`, un doublon que personne n'appelle) ; **exceptions de `004-monde-entites-et-composants` 28.1** : `src/resource/mod.rs` (les fonctions par clé), `src/resource/settings.rs` (`settings_changed_at`) ; `src/stage/need.rs` (les deux seules lectures des paramètres de ressource) ; les tests du lot réunis dans `tests/l8a_share_read.rs` (second tour de relecture : chaque type et chaque aide écrits une fois) ; **exception du troisième tour de relecture** (2026-11-27, tour propre) : `src/stage/need.rs` (le seul retrait de `resource_key`, un doublon de `key_or_unknown`, rendue visible dans la crate)
- **Dépend de** : `ecs-L6a` (fusionné) ; ne touche aucun fichier de `levee-ecs-b` ni d'`ecs-L7`
- **Critère de fin** : ses tests ; `tools/check.sh`
- **Tests et bancs portés** : `share_reads_a_resource_like_the_world`, `share_reads_from_several_tasks_at_once`, `share_read_during_a_write_answers_no` ; `004-monde-entites-et-composants` 28.1 : `resource_by_key_matches_by_type`, `settings_changed_at_follows_applied_and_installed_copies`, `system_resource_parameters_read_by_key`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
