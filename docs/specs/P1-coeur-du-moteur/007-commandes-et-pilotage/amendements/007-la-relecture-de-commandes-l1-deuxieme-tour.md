# La relecture de `commandes-L1`, deuxième tour

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 7 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que la relecture de `commandes-L1` (tour 2) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un travail lancé par une commande (export d'un script, reprise d'un point de reprise) porte sa propre invocation ; la commande répond `Pending` avec le numéro du travail, le résultat vient par la fin du travail ; une invocation n'a jamais deux réponses | §3.4, §3.17 |
| 2 | défaire un pas d'agent sous lequel un geste d'une personne a fondu une modification plus récente du même champ est refusé (`history.selective_undo_blocked`) : la valeur d'avant le pas d'agent effacerait le travail de la personne | §3.9 |
| 3 | `history.undo {group}` lit le genre du groupe (lot ou geste) ; pas d'argument `gesture` | §9.1 |
| 4 | la recherche replie le pluriel ainsi : `-ses` → `-se` après `us` et `is` (`statuses` → `status`), `-ases` → `-ase` (`cases`, `phases`), un `-as` perd seulement son `s` (`cameras`, `schemas`, `areas`) ; remplace le point 6 du amendement [`006-les-corrections-du-premier-tour-de-commandes-l1`](006-les-corrections-du-premier-tour-de-commandes-l1.md) | §3.12.2 |
| 5 | le fichier temporaire d'une écriture est créé, verrouillé et écrit par le même handle (un verrou ne bloque jamais sa propre écriture, sous Windows compris) ; le verrou est rendu après le renommage | §3.6 |
| 6 | une copie ancienne qu'on ne peut pas effacer après une écriture réussie donne un avertissement, pas un échec | §3.6 |
| 7 | une lecture d'événements ne signale un trou qu'une fois par lecteur (pertes au-delà de ce qu'il a déjà vu) ; une attente ne se réveille que si le niveau a passé son curseur | §3.10 |
| 8 | `link.connection.set_grants` ne donne jamais `approve` à un terminal qui ne l'avait pas (rappel de la règle, précisé : il le garde s'il l'avait) | §3.13 |
