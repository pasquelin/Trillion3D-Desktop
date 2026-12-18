# ecs — amendement 4
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 4 (2026-11-20, validé par DEC-233)** : ce que le deuxième tour de relecture d'`ecs-L1` a
trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | quand un document change le format d'un code temporel (champ voisin) et que le code temporel déjà en place ne va plus, c'est le champ du format qui est refusé et garde son ancienne valeur ; l'erreur porte sur lui | §3.14 |
| 2 | à la fin d'un composé, seuls les codes temporels dont le champ ou le champ de format a été donné par le document sont contrôlés : un document qui ne touche ni l'un ni l'autre ne coûte rien | §3.14 |
| 3 | `Reflected::starting()` donne la valeur de départ sans boîte ; la dérivation (`ecs-L2`) l'écrit depuis `Default` quand le type l'a, pour qu'une liste qui grandit n'alloue pas une boîte par élément | §3.14, §14 |
| 4 | l'empreinte de forme est figée à la fusion d'`ecs-L1` : un test garde les empreintes des types fournis, et tout changement de l'empreinte change ce test, exprès | §3.14, §12 |
| 5 | les fonctions publiques des décimaux de `t3dd_base` (amendement 3, point 10) écrivent dans un `&mut [u8]` assez grand, pour qu'un lecteur ou une cellule écrive sans copie intermédiaire | §4 ; `core.md` |

