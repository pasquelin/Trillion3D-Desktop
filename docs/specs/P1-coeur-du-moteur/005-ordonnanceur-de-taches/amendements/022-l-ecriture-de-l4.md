# L'écriture de L4

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 22 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que l'écriture de L4 a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (DEC-080) un minuteur périodique coûte un réveil par période, quel que soit le nombre de workers de service : le gardien du temps qui va se rendormir pose la nouvelle échéance sans réveiller personne (il la verra en se rendormant) ; s'il prend du travail ensuite, il passe son rôle comme avant ; `sleep.rs`, `worker.rs` et le modèle loom du gardien changent avec cette règle, écrits par L4 (exception à la propriété des lots, L2 déjà fusionné) ; un test compte les réveils d'un minuteur de 20 ms sur 1, 2 et 4 workers de service | §3.12, §14 |
| 2 | L4 touche aussi `queue/mod.rs` (un réexport), les tests unitaires de `sleep.rs` (réécrits sur la règle du point 7 du amendement [`021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2`](021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2.md)), `tests/l2_core.rs` (le test de `pour_frame_shelf` remplacé) et `graph/run.rs` (`job: None`) | §14 |
| 3 | un jeton de vidage refusé d'une voie de bande de frame attend dans la liste de reprise de la bande `Service`, et le vidage tourne alors en bande `Service` : les étagères de frame restent sans liste, aucune lecture de plus sur leur chemin | §3.7 |
| 4 | ce que les modèles loom ont demandé : les listes de reprise tiennent, en plus du compte des jetons en attente, un compte des prises (écrit seulement quand un jeton attend) et un nouvel essai du remplissage ; la pose de l'échéance des minuteurs commence par une barrière ; la prise de la tête d'une voie est une comparaison-échange | §3.7, §3.12 |
| 5 | interface en plus de l'esquisse : `SteppedJob::name()` (le nom du type par défaut), `Running { permille, stage }`, `TaskContext::publish_progress`, les lectures `JobStatus`, `TimerStatus`, `LaneReading`, `TimerReading`, l'erreur `LaneClosed` et `JOB_SLOTS_MAX` | §4 |
