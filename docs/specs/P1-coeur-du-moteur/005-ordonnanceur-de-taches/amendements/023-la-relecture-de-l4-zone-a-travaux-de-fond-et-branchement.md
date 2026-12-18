# La relecture de L4, zone A : travaux de fond et branchement

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 23 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que la relecture de L4 a trouvé (zone A : travaux de fond et branchement). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | une place de travail de commande ne manque jamais : la réserve `command_places` vaut `job.max_running` plus le nombre de participants qui peuvent jouer un pas en même temps (un travail fini ou mis de côté rend sa place au registre avant de la rendre à l'ordonnanceur) ; test avec `job.max_running = 1` et un appelant qui relance à l'événement de fin | §3.7 (amendement [`021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2`](021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2.md) point 3) |
| 2 | l'annulation vise une génération : `cancel_job` range la génération annulée avec le drapeau, et seul ce travail-là la voit (jamais le travail neuf qui a repris la place) | §3.7 |
| 3 | l'annulation atteint un travail en pause d'énergie : comparaison-échange de l'état en pause vers « en file », puis le jeton est posé ; un travail de commande joue alors son dernier pas avec l'annulation (`step_job` la voit) et rend sa place | §3.7 (amendement [`021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2`](021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2.md) point 9) |
| 4 | (DEC-080) un pas qui rend `Continue` sur un worker de service ne réveille personne : le worker reprend lui-même le jeton ; une prise sur une liste de reprise vide ne coûte qu'une lecture relâchée, la barrière et la lecture ordonnée ne se paient que sur une prise réussie (le point 8 du amendement [`021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2`](021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2.md) se lit ainsi) | §3.7 |
| 5 | un pas bloquant d'un travail du moteur ne part jamais sur un worker de frame : quand la famille de service n'a plus de worker (`task.service_workers` à 0), il va sur l'étagère de la bande `Deferred` | §3.7 |
| 6 | la fiche du thread garde un refus de la marge de minuterie à part (`slack_refused`), distinct du refus de classe, et un `take_class` ne l'efface pas ; `JobStatus` dit pourquoi le fond est en pause (économie d'énergie, thermique, batterie) ; l'étape d'un travail s'écrit sans perte (pas de `try_borrow_mut` qui peut échouer) et se remet à vide quand une place est reprise | §3.7, §4 |
| 7 | (DEC-080) les places de travaux sont alignées sur la ligne de cache ; la file d'une place que seul un fil touche peut être autre chose qu'une `BoundedQueue` (une file simple sans atomiques), sans allocation après la création | §3.7 |
