# La relecture de L3, second tour

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 16 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que le tour 2 de la relecture de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | précise le amendement [`015-les-corrections-du-premier-tour-de-l3`](015-les-corrections-du-premier-tour-de-l3.md) point 3 : le compteur des exécutions closes n'avance que par `fetch_max` ; `wait` et `is_done` savent qu'une exécution est finie par ce seul compteur ; l'issue se lit sans que le worker qui l'écrit attende jamais un lecteur (deux places alternées selon la génération, ou un compteur de séquence) : aucun verrou qui tourne sur le chemin d'une image | §4 |
| 2 | précise le amendement [`014-la-relecture-de-l3-premier-tour`](014-la-relecture-de-l3-premier-tour.md) point 7 : un signal de jalon porte le pas de son exécution, et un signal périmé est jeté ; un signal dont la pose est refusée ne compte pas ; `EndRun` remet à zéro les nœuds qui n'ont pas fini | §3.7, §4 |
| 3 | la liste d'attente des départs et suites quand toutes les files sont pleines est réservée à la création du participant et agrandie au repos ; pleine, la tâche reste en main et se repose après la suivante : jamais d'allocation pendant une image | §3.7 |
| 4 | précise le amendement [`015-les-corrections-du-premier-tour-de-l3`](015-les-corrections-du-premier-tour-de-l3.md) point 5 : un worker lent ne rend le dernier lot d'un nœud que si un worker de frame dort ou cherche ; sinon il l'exécute (pas de va-et-vient) | §3.7 |
| 5 | remplace la seconde moitié du amendement [`014-la-relecture-de-l3-premier-tour`](014-la-relecture-de-l3-premier-tour.md) point 8 : le cache des graphes d'un participant est indexé par numéro d'emplacement (version et corps par case), agrandi au repos avec la table : une lecture par tâche, sans parcours ; le réglage `task.graph_cache_entries` est retiré du §9 et de `GraphConfig` | §3.7, §9 |
| 6 | un départ armé (`run_graph_after`) dont la pose échoue reprend aussi la suite armée après lui, par une boucle : aucune exécution armée n'est laissée occupée | §3.7 |
| 7 | une tâche fixée par la réserve (`spawn_fixed_to`) vers un thread parti rend `task.bound_thread_gone`, comme un nœud lié | §4 |
| 8 | `GraphError::ExclusiveUnordered` et son code, que plus rien ne produit (amendement [`014-la-relecture-de-l3-premier-tour`](014-la-relecture-de-l3-premier-tour.md)), sortent de l'interface et de la liste fermée ; `AccessSet::conflicts` sort s'il n'a pas d'appelant | §4, §9 |
| 9 | une panique pendant la liaison (`bind`) est écrite au journal avec son message, puis rendue `task.bind_failed` ; la recherche d'un nœud du cycle se fait en temps linéaire (un prédécesseur retenu par nœud) | §3.8 |
