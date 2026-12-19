# Ce que `ordonnanceur-L1` demande au socle

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 17 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : ce que `ordonnanceur-L1` demande au socle.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `NameKey::new` est une fonction constante, pour qu'un nom connu à la compilation soit vérifié à la compilation (`t3dd_topology` en tire le nom de repli d'un niveau) ; les règles du nom ne changent pas, et la longueur tient dans un octet, vérifiée à la compilation | §4 |
| 2 | `t3dd_base::noise` porte la règle du bruit des mesures (DEC-103), écrite par `ordonnanceur-L1` (`ordonnanceur.md` amendement [`003-ce-que-le-lot-l1-a-trouve`](../../005-ordonnanceur-de-taches/amendements/003-ce-que-le-lot-l1-a-trouve.md) et amendement [`004-le-second-tour-de-la-relecture-de-core-l1`](004-le-second-tour-de-la-relecture-de-core-l1.md)) | §4 |
