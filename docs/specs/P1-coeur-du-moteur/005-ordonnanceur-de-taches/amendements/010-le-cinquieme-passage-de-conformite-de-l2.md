# Le cinquième passage de conformité de L2

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 10 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que le cinquième passage de conformité de L2 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `wake_worker` qui rend le dernier compte pose la barrière, relit le prédicat, et réveille par `wake_one` si du travail que prend n'importe quel dormeur attend et que personne d'autre ne cherche | §3.14 |
| 2 | le prédicat « travail d'un dormeur » applique la règle de fin de file pour un lent (une file d'au moins deux tâches, une étagère de plus d'une tâche) ; les étagères de tâches bloquantes sont du travail réservé aux workers de service (un attaché ne les compte pas) | §3.13, §3.14 |
| 3 | le passage de rôle du gardien se décide au moment où il trouve du travail, et seulement s'il n'était pas compté comme chercheur à ce moment ; quand le dernier chercheur part sans travail alors qu'une échéance est posée, un worker de service est réveillé pour la garder | §3.9 |
| 4 | après `set_wanted`, un `notify` sur chaque famille dont le prédicat change (famille passée à 0 : l'étagère devient prenable par les attachés) | §9 |
| 5 | `close_frame_run` et la pose sur l'étagère réservée ont chacun une barrière `SeqCst` entre leur écriture et leur lecture | §3.13 |
| 6 | précise le amendement [`009-le-protocole-de-recherche-et-de-sommeil-ecrit-une-fois`](009-le-protocole-de-recherche-et-de-sommeil-ecrit-une-fois.md) point 3 : une lecture `SeqCst` du masque qui suit une opération `SeqCst` du compteur suffit, sans barrière séparée ; le modèle loom a un scénario ciblé par mécanisme (fonctions seules, 3 ou 4 fils), et la chaîne `Found` a un test pas à pas | §3.14, §12 |
