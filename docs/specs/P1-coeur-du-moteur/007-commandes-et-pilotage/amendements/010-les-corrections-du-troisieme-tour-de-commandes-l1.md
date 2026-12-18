# Les corrections du troisième tour de `commandes-L1`

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 10 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que les corrections du tour 3 de `commandes-L1` ont précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le nombre de pertes est exact pour un abonnement ; pour une lecture par numéro (`event.read` sans abonnement), c'est une borne haute (au plus ce que l'anneau a écrasé, au plus l'écart de numéros), exacte quand le sujet est seul à émettre | §3.10 |
| 2 | formes candidates de la recherche : un mot de trois lettres ou moins n'a que lui-même ; `-ies` donne aussi `-y` (complète le amendement [`009-la-relecture-de-commandes-l1-troisieme-tour`](009-la-relecture-de-commandes-l1-troisieme-tour.md) point 3) | §3.12.2 |
| 3 | une écriture relit `pending/` au plus une fois, quand elle trouve une fiche qu'aucune lecture n'a nommée ; le verrou de chaque fichier est rendu juste après son renommage, et le journal de rejeu garde la prise du verrou (un rejeu ne recrée jamais le temporaire) | §3.6 |
