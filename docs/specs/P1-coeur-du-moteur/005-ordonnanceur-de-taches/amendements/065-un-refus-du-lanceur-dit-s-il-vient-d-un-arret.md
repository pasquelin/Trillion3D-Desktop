# Un refus du lanceur dit s'il vient d'un arrêt

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 65 de cette spec.

**Précision, « Un refus du lanceur dit s'il vient d'un arrêt » (2026-12-11 ; validé par le mainteneur avec `commandes.md` amendement [`070-le-nouveau-point-ecrit-puis-l-ancien-efface`](../../007-commandes-et-pilotage/amendements/070-le-nouveau-point-ecrit-puis-l-ancien-efface.md), dont il est la ligne jumelle, questionnaire du 2026-12-12 (DEC-315))** : ce que `commandes.md` amendement [`070-le-nouveau-point-ecrit-puis-l-ancien-efface`](../../007-commandes-et-pilotage/amendements/070-le-nouveau-point-ecrit-puis-l-ancien-efface.md) point 12 demande au lanceur des travaux des commandes. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`JobRunner::refused_for_stop(&self, error: &CommandError) -> bool`** (la méthode neuve de `BackgroundRunner`, par défaut `false`, `commandes.md` amendement [`070-le-nouveau-point-ecrit-puis-l-ancien-efface`](../../007-commandes-et-pilotage/amendements/070-le-nouveau-point-ecrit-puis-l-ancien-efface.md) point 12) : `true` quand le code du refus est `task.stopping` (`TaskError::Stopping`, rendu par `JobRunner::spawn` quand l'ordonnanceur s'arrête, par `refusal`), `false` pour tout autre refus (`task.job_table_full` d'une réserve pleine). Le lanceur lit le code qu'il possède, jamais son drapeau d'arrêt au moment où le registre ferme le travail : la décision tient au refus lui-même. Un refus d'arrêt fait finir le travail `cancelled`, ses points gardés, et l'arrêt du moteur ne perd jamais un travail reprenable. | `crates/t3dd_tasks/src/job.rs` (`JobRunner`) |
| 2 | **Coût** : une comparaison de deux codes, une fois par refus, hors de toute image. | — |
| 3 | **Essai** : `a_refusal_says_a_stop_by_its_code` (`crates/t3dd_tasks/src/job.rs`, module `panic_tests`) : le refus de `TaskError::Stopping` rend `true`, celui de `TaskError::JobTableFull` rend `false`. | `crates/t3dd_tasks/src/job.rs` |
