# 105 — `reglages-L4b`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : les commandes setting. du §9 (dont setting.get_fingerprint, DEC-136) et la commande neuve 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `reglages-L4b` (`001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`)
- **Contenu** : les commandes `setting.*` du §9 (dont `setting.get_fingerprint`, DEC-136) et la commande neuve `setting.user.save`, par la macro, chacune là où le tableau de `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md` la place (`immediate`, S2, ou S2 puis un travail puis S2) ; préparations et poses des fichiers d'auteur (le compilateur des profils part avec le travail) ; fichier du joueur posé à S2 et écrit après `setting.user_save_delay_ms` ; jeu de commandes et sujets inscrits ; `SettingsSearch` (classement de `t3dd_command`) ; marques `untrusted` ; parité C-8 ; les deux refus
- **Fichiers possédés** : `crates/t3dd_settings/src/commands/**` sauf les fichiers de `reglages-L4a` ; `crates/t3dd_settings/tests/commands_*` sauf ceux de `reglages-L4a` ; **exceptions écrites** : les lignes de ses modules et réexportations dans `src/commands/mod.rs` ; l'appel de lecture de `read_settings_text` dans `src/file/storage.rs` (lecture bornée) ; la section des commandes de `docs/help/en/settings/settings.md` ; `begin_lot` lit le nombre d'abonnés par identité (`commandes-L11`, `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md` point 25) ; l'appel passé au service par `invocation_word` (point 24)
- **Dépend de** : `reglages-L4a` ; `commandes-L11`
- **Critère de fin** : `setting_commands_reachable` (C-8, trois surfaces), `system_cannot_send_setting_command`, `untyped_setting_command_from_system_refused`, `export_marks_file_texts_untrusted`, `setting_order_kept_among_global_commands`, `author_file_command_waits_for_the_compiler`, `failed_author_file_job_gives_the_compiler_back`, `pose_refused_after_write_says_so`, `file_changed_on_disk_is_taken_in`, `user_file_written_once_after_the_delay`, `dry_run_of_a_file_command_writes_nothing`
- **Tests et bancs portés** : ses `tests/commands_*`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
