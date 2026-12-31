# 104 — `reglages-L4a`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : les réglages setting. laissés à L4 : setting.strict_files, schema_directive, dev_user_dir,

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `reglages-L4a` (`001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`, 2026-11-24 : L4 coupé en deux, part tout de suite)
- **Contenu** : les réglages `setting.*` laissés à L4 : `setting.strict_files`, `schema_directive`, `dev_user_dir`, `user_file`, `user_save_delay_ms`, `unreadable_user_file_suffix`, `list_page_size`, `facts_override`, `queue_capacity`, `file_max_depth` et `file_max_bytes` (qui forment `FileLimits`), et `setting.user.follow_platform` (ensemble de portée `user`) ; `SettingsCatalog` (copie de l'index, schéma `index` et `full` : c'est l'ancien `SettingsRegistry::schema`) ; `SettingsService` et la passe de réglages du lot (`open_pass`, `apply_entry`, `close_pass`, `apply_batch` réécrit sur elle ; une version par lot au plus ; qui dépose : `frame-L3`, après S2) ; `try_write`, `try_clear` ; `follow_platform` dans le registre ; l'échéance et le lancement des fichiers du joueur à écrire (`next_due`, `start_due_saves`) ; le travail de `setting.schema.generate`, `file.merge` et `file.migrate` en fonctions ordinaires ; les codes du §9 qui manquent, dont `setting.written_not_applied` et `setting.file_changed_on_disk` ; les sujets ; la page `docs/help/en/settings/settings.md`, tirée du schéma
- **Fichiers possédés** : `crates/t3dd_settings/src/commands/mod.rs`, `service.rs`, `catalog.rs`, `declared.rs`, `topics.rs`, `work.rs` ; `crates/t3dd_settings/tests/commands_service.rs`, `commands_schema.rs`, `commands_coverage.rs` ; `docs/help/en/settings/settings.md` ; **exceptions écrites** : `pub mod commands` dans `src/lib.rs` ; les codes neufs et leur place dans `ALL` de `src/codes.rs` ; dans `src/registry/engine.rs` la passe, `try_write`, `try_clear`, `follow_platform` (`user_create` et le passage de vrai à faux) ; dans `src/registry/mod.rs` ce qu'il faut pour les rendre publics ; au manifeste, `serde_json` et, pour les tests, `jsonschema` (DEC-234)
- **Dépend de** : `reglages-L1`, `L2`, `L3` ; `commandes-L1`, `L2` (tous fusionnés) ; **pas** `commandes-L11`
- **Critère de fin** : `one_pass_one_version`, `pass_equals_batch`, `pass_allocates_nothing_in_steady_state`, `track_born_in_pass_gets_later_changes_only`, `try_write_matches_write`, `user_profile_follows_platform_when_asked`, `follow_platform_off_poses_current_values`, `schema_matches_validation`, `schema_builds_once`, `manual_matches_schema`, `schema_file_validates_all_shipped_files`, `development_settings_absent_from_production`, `two_setting_sets_pass_the_domain_check`, `settings_coverage` (C-9 sur les déclarations présentes, `#[ignore]`, lancé par l'étape `settings-coverage`)
- **Tests et bancs portés** : `tests/commands_service.rs`, `tests/commands_schema.rs`, `tests/commands_coverage.rs`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
