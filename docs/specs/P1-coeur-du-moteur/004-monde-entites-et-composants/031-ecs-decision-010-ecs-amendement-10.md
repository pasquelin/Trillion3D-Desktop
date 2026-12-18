# ecs — amendement 10
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 10 (2026-11-23, validé par DEC-233)** : ce que les tests de `commandes-L1` ont trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le lecteur de la réflexion applique en entrée la règle des entiers de 64 bits (`commandes.md` §3.3.1), sous une seule forme, celle du schéma : un entier dont la plage dépasse 2⁵³ se lit seulement en texte décimal, un entier dont la plage tient dans 2⁵³ seulement en nombre JSON ; l'autre forme est refusée avec le code de genre faux. Le lecteur et le schéma disent ainsi la même chose. La règle vaut pour l'entrée JSON des commandes (`ReflectSeed` pose `with_one_integer_form()`), pas pour le format texte des fichiers, qui lit un entier en nombre ; un compteur passé en argument reçoit une plage sous 2⁵³ et reste un nombre. Écrit par `commandes-L1` (le lecteur de `t3dd_reflect`, permis à ce lot pour cela), avec les deux entrées rendues à `validator_agrees_with_schema` | §3.14, `commandes.md` §3.3.1 |

