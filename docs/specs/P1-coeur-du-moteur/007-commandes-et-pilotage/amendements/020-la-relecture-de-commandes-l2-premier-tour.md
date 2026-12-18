# La relecture de `commandes-L2`, premier tour

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 20 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que le tour 1 de la relecture de `commandes-L2` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `applied_at_boundary` (un travail de fond qui modifie un document à la frontière, §3.7.1) n'est permis qu'aux classes `edit`, `persist` et `destroy` ; la macro et `check_decl` le refusent ailleurs | §3.7.1, §4 |
| 2 | deux sujets du même nom sont refusés, dans un ensemble par la macro et entre ensembles par le registre ; le résumé d'un sujet suit `SUMMARY_MAX_CHARS` comme celui d'une commande | §3.2, §4 |
| 3 | la grammaire d'un verbe, la recherche d'un champ et d'un chemin au premier niveau, et le nombre minimum de segments d'un nom vivent dans `t3dd_command::grammar` en `const fn` ; la macro les appelle par `__macro_support`, sans en écrire de copie dans la crate qui déclare | §3.2 |
| 4 | une marque `#[cfg(…)]` posée sur une commande est refusée avec un message (la macro ne la recopie pas sur ce qu'elle écrit) ; deux noms de fonction qui donneraient le même `<Fonction>Command` sont refusés avec un message | §3.2 |
