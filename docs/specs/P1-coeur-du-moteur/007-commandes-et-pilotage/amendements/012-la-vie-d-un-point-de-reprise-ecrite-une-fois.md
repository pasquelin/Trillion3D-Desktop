# La vie d'un point de reprise, écrite une fois

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 12 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : la vie d'un point de reprise, écrite une fois (les passages de conformité de `commandes-L1` ont trouvé des courses à chaque correction locale). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | une reprise prend d'abord le verrou du point (tenu : `busy`), puis **prend** le point par un renommage atomique (`<nom>.ckpt` → `<nom>.ckpt.taken-<jeton du processus>`) : un seul gagnant, le perdant reçoit `busy` ou « introuvable » ; le gagnant lit le point pris, lance le travail, puis efface le point pris ; si le lancement est refusé ou si la reprise est annulée avant le lancement, le point pris est renommé en arrière (jamais perdu) ; un point pris dont le processus n'existe plus (jeton inconnu, verrou libre) redevient un point au ménage | §3.4 |
| 2 | le `.lock` d'un travail porte le jeton du processus dans son nom et naît avec le travail, avant tout point ; le ménage n'efface un `.lock` sans `.ckpt` que s'il est d'un processus dont le jeton n'est plus vivant (verrou libre) **et** plus vieux que `job.checkpoint_lock_grace_ms` (réglage, défaut 60 000) ; jamais un `.lock` d'un travail de ce processus qui vit | §3.4, §9 |
| 3 | la fin d'un travail efface le `.ckpt`, puis rend le verrou, puis efface le `.lock` ; un refus du lancement rend le point par un renommage en arrière, sans réécrire un octet ; chaque opération de la fin passe par son propre appel (une réponse tardive n'empêche pas les suivantes) | §3.4 |
| 4 | une place réservée a un état à elle, caché de `job.list` et de `job.status` jusqu'au lancement | §3.4 |
| 5 | la vie d'un point (écrit, pris, rendu, effacé, abandonné) est décrite par une table d'états dans le code, et chaque transition a son test, deux reprises simultanées comprises | §3.4 |
