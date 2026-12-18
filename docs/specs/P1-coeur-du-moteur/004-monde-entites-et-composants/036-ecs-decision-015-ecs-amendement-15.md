# ecs — amendement 15
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 15 (2026-11-23, validé par DEC-233)** : ce que la relecture d'`ecs-L3` (tour 3) a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un changement de structure prend en exclusif, au moment de sa vérification, les magasins et dispositions qu'il touchera, et les garde jusqu'à sa fin : une part qui arrive ensuite, même pour un instant, rend `Busy` sans jamais faire échouer le changement à moitié. Le drapeau de l'amendement 12 reste ce qu'une part lit ; les gardes sont ce que le changement tient | §3, amendement 12 |
| 2 | une part emprunte les dispositions une fois par tâche : `StorageShare::layouts()` rend une lecture (`LayoutsRead`) qui porte `blocks`, `groups`, `rows`, `entity_at`, sans nouvel emprunt ni barrière par appel | §4 |
| 3 | `reserve_rows` refuse un groupe qui ne correspond pas à l'archétype (`None` sur un archétype groupé, `Some` sur un archétype sans groupe) ; plusieurs groupes nouveaux réservés à la suite ont chacun leur liste et leur place | §4, amendement 12 point 2 |
| 4 | `trim` vérifie toutes les colonnes de tous les archétypes visés avant de rendre quoi que ce soit ; le rapport compte tout ce qui a été rendu | §3.10 |

