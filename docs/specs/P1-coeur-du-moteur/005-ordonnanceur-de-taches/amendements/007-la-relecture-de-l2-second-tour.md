# La relecture de L2, second tour

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 7 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que la relecture de L2 (tour 2) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | la file des rapports du conseil de performance a son propre réglage, `task.perf_hint.queue_slots` (défaut 64, 8 à 4 096, `machine = none`, appliqué au démarrage) ; elle réveille son propriétaire à mi-file, soit en quelques lots au lieu de plusieurs secondes ; L5 le déclare | §3.23, §9 |
| 2 | sans worker de service, le participant attaché qui attend (`wait_task`) fait aussi le travail du gardien du temps (`take_due`, conseil de performance), comme `pump` | §3.15, §3.23 |
| 3 | `task.perf_hint = off` ferme la session tout de suite ; `auto` la rouvre (§9, immédiat) | §9 |
| 4 | quand `pin_workers` passe à `off` ou que la règle ne donne plus d'unité, le worker est replacé sur toutes les unités du processus au repos suivant | §9 |
| 5 | quand `frame_helps_background` passe à `never`, l'étagère réservée aux workers de frame est versée dans la file de fond de service | §3.13, §9 |
