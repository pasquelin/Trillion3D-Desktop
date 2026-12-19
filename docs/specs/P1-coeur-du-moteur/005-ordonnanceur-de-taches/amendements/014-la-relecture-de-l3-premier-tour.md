# La relecture de L3, premier tour

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 14 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que le tour 1 de la relecture de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | « son poseur la prend » (§3.20) ne vaut que pour un poseur worker : une tâche de graphe posée par un thread attaché prévient toujours, car il peut quitter `pump` ou `wait` en laissant sa file. Un nœud ou une tâche lié à un fil attaché vise cet attachement. Si un autre fil a pris la place depuis, il échoue en `task.bound_thread_gone`. | §3.20 |
| 2 | la panique est attrapée aussi autour d'une tâche enfant (à toute profondeur) et autour du `plan()` d'un nœud de système, et traitée comme celle d'un lot : l'unité du nœud est comptée, l'entrée revient toujours | §3.24 |
| 3 | une tâche enfant porte le nœud de son parent, à toute profondeur : un petit-enfant est compté dans le nœud, qui ne finit qu'après lui | §3.7 |
| 4 | chaque participant, attachés compris, dit son cache propre (« au repos ») aussi au départ d'une exécution qu'il lance, pas seulement dans `pump`, `wait` et à son départ | §3.7 |
| 5 | code ajouté à la liste fermée et au §9 : `task.output_needs_growth` (un manque de place de `BlockOutput`, distinct de `task.output_busy`) ; la pose dans une boîte de réception distingue « pleine » de « thread parti » (`task.inbox_full`, `task.bound_thread_gone`) | §3.18, §4, §9 |
| 6 | l'issue d'un nœud exclusif (`RepeatStep`, `EndRun`, comme `Continue` et `Finish`) s'applique à sa dernière unité, quand ses enfants ont fini | §3.7 |
| 7 | `signal_milestone` est refusé hors d'une exécution en vol, et un jalon ne compte qu'un signal par pas | §3.7, §4 |
| 8 | la pile des nœuds finis d'un participant grandit au repos (`at_rest`), jamais pendant une image : la table tient le plus grand nombre de nœuds installé ; le cache des graphes est réservé à la création du participant, suit le nombre de graphes vivants (agrandi au repos) et remonte en tête l'entrée qui sert ; le défaut de `task.graph_cache_entries` est « le nombre de graphes vivants » | §3.7, §9 |
| 9 | une exécution lancée sans port (`run_graph`) qui échoue le dit à son attente : `wait` et `is_done` rendent l'issue (`Done`, `Ended`, `Failed`) | §4 |
| 10 | quand toutes les files sont pleines, un départ ou une suite se fait par une boucle, jamais par un appel récursif ; le retrait d'un graphe qu'un lecteur tient rend `Busy` | §3.7 |
