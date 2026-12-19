# L'écriture de L3

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 13 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que l'écriture de L3 a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | les erreurs de compilation, de liaison et d'installation d'un graphe ont leur type, `GraphError` (pas `TaskError`) ; codes ajoutés à la liste fermée et au §9 : `task.graph_unknown_node`, `task.graph_too_large` (au-delà de 65 534 nœuds ou 65 535 blocs), `task.output_out_of_range`, `task.bound_thread_gone` (un nœud lié à un thread parti avant de l'exécuter : le lot échoue proprement) | §4, §9 |
| 2 | `install_graph` rend `InstallRefused` avec le graphe (pour le réessayer) ; `signal_milestone` rend un résultat ; `RunInput::step_mark()` (0 par défaut) est le pas opaque du amendement [`012-le-debut-de-l3-le-graphe`](012-le-debut-de-l3-le-graphe.md) point 4 ; une contrainte d'ordre désigne un nœud par sa place dans la liste ; `SuspendedSystem` porte aussi le nom du système et l'emplacement de son graphe | §4 |
| 3 | l'entrée d'une exécution vit, pendant un lot, dans une file d'une seule place : un nœud exclusif la retire puis la remet (une prise et un rendu atomiques, sans demander que l'entrée soit `Sync`) | §3.8 |
| 4 | après l'installation d'un graphe, chaque worker endormi est réveillé une fois pour vider son cache, afin que l'ancien graphe soit libéré ; jamais en régime établi | §3.7 |
| 5 | `Scheduler::suspended_systems()` et `resume_system()` sont à L3 ; la commande `task.system.resume` et ses sujets restent à L5 | §3.24, §14 |
