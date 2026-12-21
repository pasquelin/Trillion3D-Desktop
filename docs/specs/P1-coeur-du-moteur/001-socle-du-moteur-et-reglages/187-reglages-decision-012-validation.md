# reglages — amendement 12
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Amendement 12 (2026-11-23, validé par DEC-233)** : ce que la conformité du lot L2 (macros) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un réglage par clé (`KeyedSetting<T>`) tient **une valeur scalaire par clé** : ni texte, ni `Option`, ni liste, ni autre conteneur ; la macro le refuse à la compilation. Raison : l'écriture d'une clé après le gel n'alloue rien (§3.3, zéro allocation), ce qu'un texte ou un conteneur par clé ne tiendrait pas. Un besoin de texte par clé passe par un ensemble par domaine | §3.3 |

