# Ce que l'écriture de L2 a trouvé

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 5 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que l'écriture de L2 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le graphe se branche sur le noyau par un appel direct, le plus rapide : `ordonnanceur-L3` ajoute son bras dans `participant/worker.rs` (`run_found`) et sa forme dans `queue/task_ref.rs`, qui laisse libres les deux bits de forme ; ces deux fichiers de L2 lui sont permis pour cela seulement | §3, §14 |
| 2 | sept files globales au lieu de quatre : s'ajoutent le fond réservé aux workers de frame et deux files de tâches bloquantes (service, fond), pour tenir le plafond des bloquantes sans jamais reposer une tâche ; une tâche `Service` ou `Deferred` posée par un participant va droit à la file globale de sa bande | §3 |
| 3 | une tâche en boîte (une fermeture `Send` mais pas `Sync`) vit dans une place de la réserve des tâches en boîte ; leur nombre est le réglage `task.boxed_task_slots`, dont le défaut suit la règle de `task.global_queue_slots` ; L2 le porte dans `SchedulerConfig`, L5 le déclare | §3, §9 |
| 4 | formes du §4 : `ThreadProvider::spawn` prend une taille de pile ; `DedicatedSpec` a `role`, `class: Option<ThreadClass>`, `stack_bytes: Option<u64>` (le défaut vient du réglage du rôle) ; `WorkerLocal::with_mut` rend `Option<R>` | §4 |
| 5 | entrent au §4 : `Scheduler::start_with(config, topology, provider)`, `spawn_fixed_to(AttachedId, …)`, `is_finished`, `cancel`, `set_perf_hint(sink)`, `report_lot_duration`, `wake_service_at` et `clear_service_deadline` (le gardien du temps), `open_frame_run` et `close_frame_run`, `advance_stage`, `throttle_reading`, `status`, `thread_list` ; `AttachedThread::wait_task(TaskHandle)`, l'attente coopérative d'une tâche en boîte (celle d'un `RunTicket` reste à L3) | §4 |
| 6 | `SchedulerConfig` ne porte que les valeurs posées par l'auteur ; les règles dérivées de la sonde (rapport entre niveaux, facteur, seuil de retour) sont calculées par l'ordonnanceur depuis sa propre mesure ; L5 aligne la déclaration des réglages sur cette config | §9 |
| 7 | `loading_only` agit comme `between_runs` tant que la frame ne dit pas quelles pistes simulent ; le lot de `frame.md` qui le dit le raccorde | §3.15 |
| 8 | en L2, la règle de fin de nœud est approchée : un worker lent qui aide ne vole qu'une file d'au moins deux tâches ; la règle sur « les derniers lots d'un nœud » est écrite par L3, qui connaît les nœuds | §3.23 |
| 9 | un changement de famille ajoute ou retire des workers par famille, il ne change pas un worker de famille ; une classe changée est reposée au repos suivant du thread | §3.15 |
| 10 | `task.pin_workers` n'était porté par aucun lot : `ordonnanceur-L2` l'applique, à sa reprise, au démarrage de chaque worker, par une fonction `pin_current_thread(unit)` qu'il écrit dans `t3dd_topology` (fichier nouveau `src/pin.rs`, permis à L2) : `gdt-cpus` sous macOS, Linux et Windows là où il le sait, `rustix` sous Android et Linux ; macOS, qui ne fixe pas un thread à une unité, rend `unsupported_on_platform`, que `task.worker.list` montre (L5) | §3.3, §9, §14 |
| 11 | `OsThreadId` est l'identifiant du système sous Linux et Android, le numéro du moteur ailleurs | §4 |
| 12 | `zero_worker_threads_run_everything_on_caller` couvre en L2 les tâches fixes et en boîte des quatre bandes ; L3 y ajoute la variante avec un graphe | §12 |
| 13 | la sonde et la remesure ne tournent qu'au repos d'un worker de frame après du travail ; au repos complet, rien ne sonde et le fait devient absent passé l'âge maximal ; une remesure n'a pour participants que les workers | §3.25 |
| 14 | L2 déclare ses codes dans `participant/error.rs` : `task.pool_full`, `task.inbox_full`, `task.queue_full`, `task.blocking_in_frame_band`, `task.blocking_without_worker`, `task.thread_spawn_failed`, `task.too_many_threads`, `task.stopping`, `task.unsupported_on_platform`, `task.wait_inside_task` (accordé par le amendement [`032-la-conformite-du-lot-p1-tasks-ecarts-controle`](032-la-conformite-du-lot-p1-tasks-ecarts-controle.md)), `task.wait_on_worker` ; L5 reprend la liste fermée | §9 |
