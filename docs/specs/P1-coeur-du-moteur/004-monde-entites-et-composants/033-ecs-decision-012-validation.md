# ecs — amendement 12
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 12 (2026-11-23, validé par DEC-233)** : ce que la relecture d'`ecs-L3` (tour 2) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un changement de structure du monde se signale par un drapeau « changement en cours », seul sur sa ligne de cache, par exclusion croisée : le changement pose le drapeau, barrière, puis vérifie que les magasins visés sont libres ; une part emprunte sa propre cellule, barrière, lit le drapeau et rend `Busy` s'il est posé. Côté part, une seule lecture d'une ligne que personne n'écrit pendant une frame ; les deux opérations atomiques par magasin et par tâche du §3 restent les seules écritures | §3, T-ECS-1 |
| 2 | `reserve_rows(archetype, rows, group: Option<u128>)` réserve les lignes et la liste de blocs du groupe nommé par la valeur de sa clé (`GroupKey::group_value()` ; le groupe sans clé si `None`) ; aucune allocation ensuite pour ce groupe. La valeur et non la clé : `GroupKey` est `Copy`, donc pas un objet dynamique, et un paramètre générique obligerait à nommer le type à chaque `None` | §4 |

