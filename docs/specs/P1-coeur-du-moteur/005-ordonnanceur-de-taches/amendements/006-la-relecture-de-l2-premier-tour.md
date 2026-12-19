# La relecture de L2, premier tour

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 6 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que la relecture de L2 (tour 1) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le registre des threads (inscriptions, mises à jour de classe et de placement, `thread_list`, `status`) est tenu par un verrou ordinaire : il ne sert jamais sur le chemin d'une frame (démarrage, sortie d'un thread, commandes) ; la génération d'une place avance sous ce verrou | §3.15, §4 |
| 2 | la taille de départ d'une arène est `memory.arena.initial_bytes` de `core.md` (§9 : 4 × la page lue) ; le « 1 Mio proposé » du §6 tombe | §6 |
| 3 | les compteurs d'un participant tiennent sur une seule ligne de cache (§3.17) | §3.17 |
| 4 | la session du conseil de performance a un seul propriétaire, le gardien du temps ; les rapports lui arrivent par une file bornée, et un nouveau récepteur ferme l'ancien | §3.23 |
| 5 | la marge de minuterie des threads de service vaut sous Android comme sous Linux (DEC-142) | §3.23 |
| 6 | `apply` suit pour chaque réglage le moment que dit le §9 : `conductor_class` tout de suite, tailles de pile et classes dédiées à la création du thread, `pin_workers` au repos de chaque worker (et quand la topologie change), `max_dedicated` tout de suite, le registre étant taillé au plus haut de sa plage ; un nombre n'est écrit qu'après une croissance réussie | §9 |
| 7 | une mesure du rapport entre niveaux est toujours close : celui qui voit l'échéance passée la ferme (lecture vide ou coupée) ; un worker ne refuse de dormir que s'il a une place dans la mesure et ne l'a pas encore rejointe | §3.25 |
| 8 | avec `task.frame_helps_background = never`, une tâche de fond posée par la famille de frame va à la file de fond de service | §3.13 |
| 9 | précisions des corrections : un rapport de durée ne réveille le propriétaire du conseil de performance qu'à mi-file (jamais un réveil par frame), un changement de période ou de récepteur tout de suite ; un second qui attend la même tâche reçoit `task.wait_taken` ; `SchedulerConfig::arena_initial_bytes: Option<usize>` (`None` : la règle de `core.md`) ; un échec d'ouverture de compte mémoire rend `memory.accounts_full` | §3.23, §4, §9 |
