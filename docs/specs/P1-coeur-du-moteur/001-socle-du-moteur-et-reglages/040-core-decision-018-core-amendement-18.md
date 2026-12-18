# core — amendement 18
Index : [core.md](001-core-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Amendement 18 (2026-11-20, validé par DEC-233)** : ce que `ordonnanceur-L1` demande au socle.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `NameKey::new` est une fonction constante, pour qu'un nom connu à la compilation soit vérifié à la compilation (`t3dd_topology` en tire le nom de repli d'un niveau) ; les règles du nom ne changent pas, et la longueur tient dans un octet, vérifiée à la compilation | §4 |
| 2 | `t3dd_base::noise` porte la règle du bruit des mesures (DEC-103), écrite par `ordonnanceur-L1` (`ordonnanceur.md` amendements 3 et 4) | §4 |

