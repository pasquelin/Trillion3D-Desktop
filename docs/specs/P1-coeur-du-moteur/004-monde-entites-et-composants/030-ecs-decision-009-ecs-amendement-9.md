# ecs — amendement 9
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 9 (2026-11-23, validé par DEC-233)** : ce que la relecture d'`ecs-L2` a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | nom d'une variante en `snake_case` : une suite de capitales forme un seul mot (`RGB` → `rgb`, `HDRPq` → `hdr_pq`, `Foo_Bar` → `foo_bar`) ; un nom ainsi produit est stable, il s'écrit dans les fichiers | §3.14 |
| 2 | la dérivation refuse à la compilation, à l'endroit du nom ou de l'attribut : deux champs, deux variantes ou un alias de même nom ; `range` sur un champ qui n'est pas un nombre, `length` ou `pattern` sur un champ qui n'est ni un texte ni une liste, ou sur une enveloppe ; une clé autre que `default` à côté de `skip` ; un format de code temporel invalide (cadence nulle, images sautées hors de 30000/1001 et 60000/1001) | §3.14 |
| 3 | la plage posée sur un champ enveloppe s'écrit dans le genre du champ enveloppé (lu à la compilation dans le descripteur de l'enveloppe), puis se croise avec la plage intérieure (amendement 3, point 8) | §3.14 |
| 4 | la valeur de départ d'une structure suit la règle du §3.14 : chaque champ a un `default` ou un type qui a une valeur de départ (`starting()`, lu à l'exécution) ; le descripteur ne montre un défaut que pour un champ qui porte `default` | §3.14 |

