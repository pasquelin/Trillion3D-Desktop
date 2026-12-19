# Le septième passage de conformité de L2

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 11 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que le septième passage de conformité de L2 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un gardien du temps qui part (réduction de sa famille), compté ou non comme chercheur, rend le rôle ; s'il reste une échéance et aucun autre gardien, un worker de service est réveillé pour la garder | §3.9 |
| 2 | le prédicat du sommeil du service (`sleeper_work(Service)`) compte les tâches d'image que le service aide à prendre, sous la règle de fin de file, comme `find` et `has_work` : une seule fonction décide de ce qu'un worker de service peut prendre | §3.9, §3.14 |
| 3 | à une pose d'image sous la règle de fin de file, le réveil du service lit d'abord la file du poseur, puis l'étagère, et ne lit une file que si la tâche y est entrée (pas de lecture de la file d'un autre participant) | §3.13 |
| 4 | le scénario loom du départ avec échéance est à part (3 fils : un worker qui s'endort et peut devenir gardien, un chercheur qui part sans travail, une échéance ; variantes : un gardien déjà en place, le gardien qui part) ; il vérifie à la fin qu'une échéance restante a un gardien ou un worker éveillé ; les autres scénarios ne posent pas d'échéance | §12 |
| 5 | l'armement d'une échéance (`set_deadline`) a une barrière `SeqCst` entre l'écriture de l'échéance et la lecture du gardien, en face de celle du gardien qui part (rendre le rôle, barrière, lire l'échéance) ; le scénario de l'échéance a les variantes « le gardien part, compté ou non, pendant que l'échéance est posée » | §3.9, §12 |
