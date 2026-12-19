# Ce que `ecs-L1` demande au socle

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 14 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : ce que `ecs-L1` demande au socle.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `Rate` a un constructeur constant (`Rate::new_const`, ou `new` rendu `const` s'il le peut), pour qu'un format de code temporel fixe s'écrive dans une description de type | §4 |
| 2 | `NameKey::as_str` est une fonction constante, pour que l'empreinte de forme compte un espace couleur par son nom | §4 |

`ecs-L1` les écrit, dans `crates/t3dd_base/src/rate.rs` et `crates/t3dd_base/src/label.rs` seulement, avec leurs tests.
