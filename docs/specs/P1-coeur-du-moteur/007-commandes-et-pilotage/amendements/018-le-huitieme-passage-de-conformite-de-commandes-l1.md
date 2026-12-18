# Le huitième passage de conformité de `commandes-L1`

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 18 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que le huitième passage de conformité de `commandes-L1` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | une écriture sans copie gardée porte **un seul fichier**, et n'a **ni fiche dans `pending/` ni empreinte ancienne** : temporaire écrit (et synchronisé selon `persist.sync`), renommé, dossier synchronisé selon `persist.sync`. Coupée, elle laisse soit le point neuf, soit l'ancien et un temporaire orphelin, retiré par l'écriture suivante du même point ou par la récolte (jamais le temporaire d'un autre point : un autre travail de la même commande peut écrire le sien). `keeps_copies: false` avec plus d'un fichier est refusé. Remplace le amendement [`017-les-corrections-du-septieme-passage-de-conformite`](017-les-corrections-du-septieme-passage-de-conformite.md) point 1 : la reprise sans copie disparaît, faute de fiche. Le dossier d'un point est listé une fois par point | §3.4, §3.6 |
| 2 | précise le amendement [`016-le-septieme-passage-de-conformite-de-commandes-l1`](016-le-septieme-passage-de-conformite-de-commandes-l1.md) point 2 : un registre retient aussi pour sa vie les jetons dont le verrou a été trouvé tenu (un registre vivant) et les dossiers gardés parce qu'ils tiennent un autre fichier (`Kept`) ; un essai de verrou ou un effacement qui échoue n'est pas retenu, la récolte suivante réessaie ; son ménage ne les revisite plus, son gel suivant si ; un jeton retenu tient dans un entier de 128 bits, pas dans un texte | §3.4 |
