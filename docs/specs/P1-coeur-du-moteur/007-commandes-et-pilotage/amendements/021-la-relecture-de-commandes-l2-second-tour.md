# La relecture de `commandes-L2`, second tour

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 21 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que le tour 2 de la relecture de `commandes-L2` a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | précise le amendement [`020-la-relecture-de-commandes-l2-premier-tour`](020-la-relecture-de-commandes-l2-premier-tour.md) point 4 : `#[cfg(…)]` est refusé sur une commande, un plan ou un sujet ; un `#[cfg_attr(…)]` n'est refusé que s'il pose un `cfg` sur un élément marqué ou une marque de l'ensemble ; tout autre `cfg_attr` passe | §3.2 |
| 2 | la déclaration d'une commande est un static sans nom global, écrit dans la valeur de `TypedCommand::DECL` : son adresse l'identifie, et aucun nom de l'expansion ne peut rencontrer ceux de l'auteur (les noms propres à l'expansion commencent par `__t3dd` / `__T3dd`) ; une fonction dont `<Fonction>Command` serait l'alias d'un sujet est refusée | §3.2 |
| 3 | une durée de vie nommée dans la signature d'une commande ou d'un plan est refusée, avec un message qui dit d'écrire `'_` | §3.2 |
