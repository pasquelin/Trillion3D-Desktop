# La conformité de `commandes-L1`

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 11 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que la conformité de `commandes-L1` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le verrou d'un point de reprise est pris sur un fichier voisin qui ne se lit jamais (`<nom>.lock`), tenu tant que le travail tourne ; le ménage teste ce fichier ; le point de reprise lui-même se lit toujours, Windows compris ; précise le amendement [`009-la-relecture-de-commandes-l1-troisieme-tour`](009-la-relecture-de-commandes-l1-troisieme-tour.md) point 7 | §3.4 |
| 2 | `job.resume` d'un point de reprise refuse (`busy`) un point dont le `.lock` est tenu (travail vivant, ici ou ailleurs) ; sinon il réserve la place du travail, lit et retire le point, puis lance le travail : aucune opération de stockage après le lancement (un rejeu ne relance jamais), et un point n'est jamais perdu quand le travail ne part pas ; un `.lock` est effacé à la fin de son travail même sans point écrit, et le ménage retire un `.lock` libre sans `.ckpt` | §3.4 |
| 3 | un pas de `command.run_batch` refuse une commande `Phase::Immediate` (elle se joue sur le fil de l'appelant, jamais à une frontière) ; le résultat gardé d'un travail se lit sous un verrou, sur le fil de l'appelant seulement, jamais dans une frame ; remplace « `job.status` lit sans verrou » du §3.15 | §3.11, §3.15 |
| 4 | une marque de pertes écrasée ne compte pas comme un événement perdu : le compte d'un abonnement reste exact | §3.10 |
| 5 | une fiche de `pending/` dont un temporaire est encore verrouillé (écriture d'un autre processus en cours) n'est pas reprise : l'écriture répond `busy`, à réessayer | §3.6 |
