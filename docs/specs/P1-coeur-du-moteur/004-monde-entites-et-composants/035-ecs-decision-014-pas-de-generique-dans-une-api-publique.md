# ecs — amendement 14
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 14 (2026-11-23, validé par DEC-233)** : ce que la conformité d'`ecs-L2` a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent dans les fichiers d'`ecs-L2`, en plus des exceptions des amendements 6 et 13 : `crates/t3dd_reflect/src/shape.rs` (`Fnv` visible dans la crate), `unit.rs` (`from_text` constant), `crates/t3dd_reflect/tests/derive/**`, et, dans `tests/reflection/`, `main.rs`, `contract.rs`, `recorder.rs` (la partie commune des tests) | §14 |
| 2 | l'exception à « pas de générique dans une API publique » (amendement 6, point 2) couvre aussi `derive_support::made_from<T>` et `WithoutDefault<T>`, appelés par le seul code généré ; `number_range` est privé | §4 |
| 3 | `ecs-L2b` possède aussi `crates/t3dd_reflect/src/catalog.rs` : le mot de chaque drapeau de champ vit à un seul endroit, à côté du drapeau dans `desc.rs`, et un test vérifie que chaque drapeau en a un ; le catalogue porte alors `untrusted`, `trusted`, `path` | §14, amendement 13 |
| 4 | une seule grammaire des noms à points (`is_stable_name` appelle `is_text_key`, ou l'inverse) et une seule comparaison d'octets constante, `t3dd_base::same_text` (`label.rs`, réexportée par une ligne de `lib.rs`) | §3.14 |

