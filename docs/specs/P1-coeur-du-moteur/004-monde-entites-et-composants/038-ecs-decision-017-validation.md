# ecs — amendement 17
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 17 (2026-11-23, validé par DEC-233)** : ce que `scene-L1` a demandé à la réflexion. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le lecteur de valeurs de la réflexion accepte `inf` et `-inf` pour un champ flottant (`nan` reste refusé) : une scène garde et relit un infini (`scene.md` amendement 5 point 4) | §3.7 |
| 2 | le lecteur de valeurs est réutilisable : ses piles se gardent d'une valeur à l'autre (`clear` sans rendre la mémoire) ; un chargement n'alloue plus par composant (DEC-080) | §3.7, §4 |
| 3 | les deux points sont écrits par `ecs-L2b`, qui part dès la fusion de `commandes-L1` | §14 |

