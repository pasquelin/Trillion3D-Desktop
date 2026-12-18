# reglages — amendement 50
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Amendement 50, « Le masque d'un essai à blanc, la version de ce qui se relit, l'enregistrement conditionné »** — **brouillon, à valider par l'agent qui conduit (DEC-233)** (2026-12-12 ; écrit par l'implémenteur de `lot/reglages-cible`, lot L2 d'`editeur-reglages.md`, partie de `develop` à `c49de8f4f` ; numéro vérifié libre le 2026-12-12 sur les branches locales : 49, de `lot/reglages-source-global`, est le dernier sur `develop` depuis sa fusion ; c'est la demande K d'`editeur-reglages.md`, amendement 4, §13.5 ; **ajoute** des champs et une option à des commandes qui existent ; aucune promesse retirée (DEC-264) ; aucun réglage, aucun code d'erreur, aucune crate ni dépendance neufs ; aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.

| # | Point | Pourquoi |
|---|-------|----------|
| 1 | **Le plan de l'essai à blanc d'une écriture d'un fichier** (`setting.project.set`, `setting.all_projects.set`) porte le masque en forme typée : un champ `masked_by` (le code `setting.masked`, la position qui masque et sa valeur), à côté des lignes du plan. | Un client qui veut dire « une valeur plus forte masquera celle-ci » avant d'écrire n'a aujourd'hui que le texte d'une ligne du plan. |
| 2 | **Export provisoire** : jusqu'au point 1, la crate rend publique la constante qui commence la ligne du plan d'une valeur masquée (`commands::MASKED_PLAN`), pour qu'un client la lise sans la recopier. Elle redevient privée, et l'export est retiré, quand le plan porte `masked_by`. | Une seule écriture de ces mots, celle du registre. |
| 3 | **Les versions de ce qui se relit** : `Cleared`, la réponse de `setting.save` (`FileWritten`) et `setting.get` (`GetResult`) portent la version de leur changement ou de leur lecture, comme `Written` et les événements de `setting.changed`. | Un client ne peut pas ordonner une réponse sans version contre un événement de la même ligne. |
| 4 | **L'enregistrement conditionné** : `setting.save` prend une option `if_version` ; il est refusé pour un nom dont la valeur de séance a changé depuis cette version. | Un client qui enregistre une valeur qu'il a posée en séance sait, sans relecture préalable, qu'un autre écrivain l'a changée entre-temps. |

