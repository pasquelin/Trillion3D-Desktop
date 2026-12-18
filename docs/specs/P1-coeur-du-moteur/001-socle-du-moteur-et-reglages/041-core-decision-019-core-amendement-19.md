# core — amendement 19
Index : [core.md](001-core-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Amendement 19 (2026-11-23, validé par DEC-233)** : ce que `ecs-L3` demande au socle.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un propriétaire de blocs hors de `t3dd_alloc` (le monde de l'ECS) compte ses blocs dans son compte : `MemoryAccount` rend publiques `block_taken` et `block_given_back` (un compte par bloc, jamais par valeur), si `t3dd_alloc` n'offre pas déjà un chemin compté pour des blocs ; `ecs-L3` l'écrit, dans `crates/t3dd_alloc/src/account.rs` seulement | §3.3, §4 |

