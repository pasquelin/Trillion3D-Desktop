# 187 — `reglages-retours`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : les retours des commandes setting. (la valeur d'avant, backup.restore), setting.fact.simul

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `reglages-retours`
- **Contenu** : les retours des commandes `setting.*` (la valeur d'avant, `backup.restore`), `setting.fact.simulate` qui rend ce qu'il a remplacé, `project.build_setting.set` et `list` déclarées avec leur retour
- **Fichiers possédés** : `001-socle-du-moteur-et-reglages/201-reglages-decision-023-destructrice.md` point 6 (`crates/t3dd_settings/src/commands/**`, les seules lignes concernées ; le fichier de l'outil qui déclare `project.*`, à vérifier au départ)
- **Dépend de** : `commandes-destruction-annulable` fusionné (jamais ouverts ensemble)
- **Critère de fin** : `tools/check.sh` ; les essais de `001-socle-du-moteur-et-reglages/201-reglages-decision-023-destructrice.md` (`build_setting_set_restores_from_its_copy` compris)
- **Tests et bancs portés** : `001-socle-du-moteur-et-reglages/201-reglages-decision-023-destructrice.md`

## Rapport

Le lot fait tout le contenu de la ligne. Le contrôle `tools/check.sh --lot` tourne sur GitHub, à chaque envoi de la branche `lot/retours-commandes`.

- **Session, joueur et faits** : chaque commande rend l'appel exact qui remet les valeurs d'avant. Un appel qui ne change rien rend `way_back: null`.
- **Fichiers** : chaque commande qui écrit ou retire un fichier rend `backup.restore` et le groupe des copies. `setting.file.reload` garde d'abord la version qu'un autre outil a remplacée.
- **Créations** : `setting.platform.create`, `setting.profile.create` et `setting.user.create` rendent la commande qui retire ce qu'elles ont créé.
- **`project.build_setting.list` et `.set`** : dans `crates/t3dd_cli/src/build_settings.rs`.
- **Essais** : les six essais nommés par `201-reglages-decision-023-destructrice.md` point 6, plus `a_call_that_changes_nothing_names_no_way_back`, `what_is_created_is_removed_by_its_way_back` et `save_gives_back_the_file_and_the_session`. Chacun dit la faute qu'il doit voir, et a été vu rouge sur GitHub avec elle.
Un seul ne l'a pas encore été : `a_call_that_changes_nothing_names_no_way_back`.
- **Choix** : `201-reglages-decision-023-destructrice.md`, « Choix pris au code ».

Le lot porte aussi trois restes d'une relecture, écrits chacun dans sa spec :

| Reste | Spec |
|---|---|
| La garde des fichiers, second temps | 228 |
| Les retours des commandes du monde | `004-monde-entites-et-composants/013-surface-de-commande.md`, 32.5 |
| Les retours des commandes de l'éditeur, et le contrôle d'une commande oubliée | 186 |
