# Les corrections du premier tour de L3

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 15 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que les corrections du tour 1 de L3 ont précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | remplace la première moitié du amendement [`014-la-relecture-de-l3-premier-tour`](014-la-relecture-de-l3-premier-tour.md) point 8 : la pile des nœuds finis est chaînée à travers les nœuds eux-mêmes (un lien par nœud) ; elle n'alloue jamais, et la table n'a plus à tenir le plus grand nombre de nœuds | §3.7 |
| 2 | code ajouté à la liste fermée et au §9 : `task.milestone_refused` (un jalon signalé hors d'une exécution en vol, ou deux fois dans un pas) | §4, §9 |
| 3 | précise le amendement [`014-la-relecture-de-l3-premier-tour`](014-la-relecture-de-l3-premier-tour.md) point 9 : `wait(ticket)` rend `RunWait { Finished(RunOutcome), NotYet }` et `is_done` rend `Option<RunOutcome>` ; l'issue est gardée jusqu'à la fin de l'exécution suivante du même graphe (au-delà, l'attente voit `Done`) ; une attente ne rend la main qu'après la libération de l'emplacement de l'exécution, si bien qu'une exécution lancée aussitôt n'est jamais refusée `task.graph_busy` | §4 |
| 4 | précise le amendement [`014-la-relecture-de-l3-premier-tour`](014-la-relecture-de-l3-premier-tour.md) point 2 : l'entrée remise à un port de fin (`CompletionPort::finish`) qui panique part avec lui ; le worker survit et le défaut est écrit au journal | §3.24 |
| 5 | précise le amendement [`005-ce-que-l-ecriture-de-l2-a-trouve`](005-ce-que-l-ecriture-de-l2-a-trouve.md) point 8 : un worker de la famille lente qui prendrait le dernier lot d'un nœud de frame le rend à l'étagère globale pour la famille rapide, seulement s'il existe un worker de frame ; un nœud compte ses blocs pas encore pris | §3.7 |
