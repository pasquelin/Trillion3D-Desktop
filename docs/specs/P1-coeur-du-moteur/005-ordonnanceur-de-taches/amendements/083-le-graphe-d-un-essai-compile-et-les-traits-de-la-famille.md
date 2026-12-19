# Le graphe d'un essai compilé et les traits de la famille du frame, écrits une fois

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 83 de cette spec.

**Précision, « Le graphe d'un essai compilé et les traits de la famille du frame, écrits une fois »** — à valider par le mainteneur (questionnaire). (2026-12-17 ; **aucune promesse retirée** (DEC-264), aucun réglage, aucune commande, aucun code d'erreur, aucune dépendance neuve, aucun `unsafe` ; **aucun texte écrit du moteur ne change** ; **rien dans le livré** : une aide d'essai sous les deux barrières du amendement [`040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology`](040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology.md) point 1). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`t3dd_tasks::test_support::compiled(scheduler, spec) -> CompiledGraph`** (neuve, publique, sous les deux barrières, pas sous l'exception (1) du amendement [`040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology`](040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology.md)) : `spec` compilé sur `scheduler`, un échec de l'essai, dit, quand la compilation refuse. L'aide `bound` existante la prend (compiler puis lier sans entrée) ; les quatre compilations écrites à la main de `t3dd_tasks/tests/l3_graph.rs` (un graphe qui ne se lie pas, un graphe lié à une valeur, une liaison qui panique, la version compilée par le fil du conducteur) la prennent aussi. | `crates/t3dd_tasks/src/test_support/aids.rs`, `crates/t3dd_tasks/tests/l3_graph.rs` |
| 2 | **`t3dd_tasks::test_support::frame_family() -> TaskTraits`** (neuve, publique, sous les deux barrières) : les traits d'une tâche du fond de la famille du frame, sans travail bloquant. Les essais unitaires de `src/participant/post.rs` et les programmes `tests/l2_core.rs` et `tests/l2_threads.rs` (six endroits dans ces trois fichiers) la prennent ; un module d'essai de `tests/` ne suffisait pas, l'essai unitaire de `post.rs` ne le voit pas. | `crates/t3dd_tasks/src/test_support/aids.rs`, `crates/t3dd_tasks/src/participant/post.rs`, `crates/t3dd_tasks/tests/{l2_core,l2_threads}.rs` |
| 3 | **Gardés dans les essais, chacun avec sa raison** : les modules d'essai partagés de `t3dd_tasks/tests/` (`graph_slot`, `stop_by_a_task`, `held::post_held`) ne servent qu'aux programmes d'essai de la crate : ils restent hors de `test_support`, sans API publique. | — |
| 4 | **Coût** : aucun ; rien dans le livré. | — |

**État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs (une aide d'essai écrite une fois) ; l'implémenteur n'avait pas d'outil de recherche sur internet, et il n'y avait rien à y chercher.
