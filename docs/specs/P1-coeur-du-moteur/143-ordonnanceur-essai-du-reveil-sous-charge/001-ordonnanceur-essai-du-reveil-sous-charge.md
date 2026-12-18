# 143 — `tasks-test-reveil`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un test ne fait plus échouer le contrôle complet sous la charge : no_wake_is_lost_when_a_t

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `tasks-test-reveil` (`ordonnanceur.md` amendement [`026-l-audit-tout-est-reglable-du-code-fusionne`](../005-ordonnanceur-de-taches/amendements/026-l-audit-tout-est-reglable-du-code-fusionne.md) point 21)
- **Contenu** : **un test ne fait plus échouer le contrôle complet sous la charge** : `no_wake_is_lost_when_a_task_is_posted_as_the_worker_sleeps` borne chaque cycle au lieu de la somme de ses cycles, par la correction que `levee-tasks` a écrite pour lui ; aucun code livré ne change ; rien d'autre du lot `levee-tasks` n'entre
- **Fichiers possédés** : `crates/t3dd_tasks/tests/l2_common/mod.rs`, `crates/t3dd_tasks/tests/l2_core.rs`
- **Dépend de** : aucune ; avant les fusions qui attendent
- **Critère de fin** : `cargo test -p t3dd_tasks` avec et sans options ; `tools/check.sh`
- **Tests et bancs portés** : le test lui-même, rejoué sous charge

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
