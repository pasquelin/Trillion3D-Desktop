# ecs — amendement 13
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 13 (2026-11-23, validé par DEC-233)** : `ecs-L2` se fusionne sans attendre `commandes-L1`. Les attributs de dérivation `untrusted`, `trusted` et `path` (amendement 8) sont écrits par une seconde passe, `ecs-L2b`, dès la fusion de `commandes-L1` : `crates/t3dd_reflect_macros/**` et ses tests de refus dans `crates/t3dd_reflect/src/derive_refusals.rs`, avec `derived_flags_equal_handwritten` (un champ marqué donne le même drapeau que `FieldFlags` posé à la main). Elle passe la relecture complète et la conformité comme un lot. | §14 |

