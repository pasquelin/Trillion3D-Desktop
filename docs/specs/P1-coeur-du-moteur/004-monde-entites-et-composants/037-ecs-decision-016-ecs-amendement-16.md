# ecs — amendement 16
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 16 (2026-11-23, validé par DEC-233)** : ce que la conformité d'`ecs-L3` a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4 : `StructureKind`, `StructureRecord`, `BlockRead`, `BlockWrite`, `FingerprintsWritten`, `RelationDecl`, `RelationOrder`, `CellKeyPart`, `LayoutsRead` ; `TypeRegistry` (`freeze`, `key_of`, `key_of_decl`, `keys_by_name`, `name_of`) ; `IDENTITY_MODULE`, `IDENTITY_TYPES`, `STORAGE_ACCOUNT`, `ENTITIES_ACCOUNT` ; `ComponentDecl::{of_cloneable, with_*, toggled}` ; `CellKey128::folded` ; `unrelate_now` rend `Result<bool, EcsError>` (vrai si un lien existait). Les constantes de défauts et de bornes de `registry/rules.rs` sont `pub(crate)` (lues par `src/settings` à L8) | §4 |
| 2 | entre dans les fichiers d'`ecs-L3` : `crates/t3dd_ecs/tests/l3_world/**` | §14 |
| 3 | une seule fonction FNV-1a constante : `t3dd_reflect::shape::Fnv` (`start`, `bytes`, `value`), rendue publique avec le module `shape` (`pub mod shape;` dans `lib.rs`, les autres éléments restant `pub(crate)`) ; `RuleId::of_name` l'appelle | §3.19 |
| 4 | une destruction en cascade vérifie et prend tous les magasins de toute la cascade une fois au départ : elle va au bout ou refuse avant de commencer | §3.18 |
| 5 | les compteurs d'emprunt des blocs d'une colonne sont chacun sur leur ligne de cache (`CacheAligned`), comme les magasins (§6.4) | §6.4 |
| 6 | l'empreinte des composants parcourt les entités une seule fois, avec un hacheur par type couvert, gardés d'un appel à l'autre (zéro allocation en régime établi) | §3.20 |

