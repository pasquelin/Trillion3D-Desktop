# core — amendement 20
Index : [core.md](001-core-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Amendement 20 (2026-11-23, validé par DEC-233)** : ce que la relecture d'`ecs-L2` demande au socle.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `ColorSpace::parse`, `PhotometricUnit::parse` et la vérification d'un format de code temporel (`TimecodeFormat`) sont des fonctions constantes de `t3dd_base` : la dérivation et la réflexion les appellent au lieu de recopier leurs règles (le préfixe `named:` reste privé) ; `ecs-L2` l'écrit, dans `crates/t3dd_base/src/label.rs` et `timecode.rs` seulement | §4 |


