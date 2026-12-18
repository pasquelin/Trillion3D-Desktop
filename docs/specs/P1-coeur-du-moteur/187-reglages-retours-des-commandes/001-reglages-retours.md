# 187 — `reglages-retours`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : les retours des commandes setting. (la valeur d'avant, backup.restore), setting.fact.simul

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/050-lots-lots-inscrits-le-2026-11-30-apr.md`

- **Id** : `reglages-retours`
- **Contenu** : les retours des commandes `setting.*` (la valeur d'avant, `backup.restore`), `setting.fact.simulate` qui rend ce qu'il a remplacé, `project.build_setting.set` et `list` déclarées avec leur retour
- **Fichiers possédés** : `reglages.md` amendement 23 point 6 (`crates/t3dd_settings/src/commands/**`, les seules lignes concernées ; le fichier de l'outil qui déclare `project.*`, à vérifier au départ)
- **Dépend de** : `commandes-destruction-annulable` fusionné (jamais ouverts ensemble)
- **Critère de fin** : `tools/check.sh` ; les essais de l'amendement 23 (`build_setting_set_restores_from_its_copy` compris)
- **Tests et bancs portés** : amendement 23

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
