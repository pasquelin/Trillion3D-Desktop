# La relecture de `commandes-L1`, troisième tour

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 9 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que la relecture de `commandes-L1` (tour 3) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | lots et gestes tirent leur numéro de groupe d'un seul compteur : un numéro désigne un seul groupe ; `history.undo {group}` le cherche dans tous les documents, pas coupé compris | §3.9, §9.1 |
| 2 | une annulation vérifie tout avant de défaire le premier pas ; un pas couvert par un geste n'est pas refusé quand le pas qui le couvre est défait par le même appel | §3.9 |
| 3 | la recherche compare des formes candidates : un mot donne lui-même, sans son `s` final (sauf `ss`), et sans son `es` final après `s`, `x`, `ch`, `sh` ; deux mots se rejoignent s'ils partagent une forme (`pauses`/`pause`, `aliases`/`alias`, `cameras`/`camera`, `statuses`/`status`, `cases`/`case`) ; remplace le amendement [`007-la-relecture-de-commandes-l1-deuxieme-tour`](007-la-relecture-de-commandes-l1-deuxieme-tour.md) point 4 | §3.12.2 |
| 4 | `set_grants` garde `approve` seulement si le terminal l'avait **et** si la demande le garde ; il ne l'ajoute jamais | §3.13 |
| 5 | un lecteur dont le curseur est sous le plus ancien événement gardé reçoit un trou pour le sujet ; la marque de pertes porte le total cumulé ; un abonnement ne reçoit pas les pertes d'avant lui | §3.10 |
| 6 | `ExportResult.lost_calls` vaut 0 seulement quand `from` est **après** le pas du plus ancien appel gardé (plusieurs appels partagent un pas) ; remplace le amendement [`008-les-corrections-du-deuxieme-tour-de-commandes-l1`](008-les-corrections-du-deuxieme-tour-de-commandes-l1.md) point 5 sur ce seuil | §3.17 |
| 7 | un point de reprise est verrouillé tant que son travail tourne ; le ménage n'efface jamais un point dont le verrou n'est pas libre (travail vivant d'un autre processus) | §3.4 |
| 8 | la fin d'une connexion retire de la table des confirmations les appels de cette source, approuvés compris | §3.13 |
