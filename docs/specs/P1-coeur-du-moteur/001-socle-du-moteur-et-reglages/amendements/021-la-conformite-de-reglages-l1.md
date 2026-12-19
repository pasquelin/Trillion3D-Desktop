# La conformité de `reglages-L1`

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 21 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que la conformité de `reglages-L1` a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `t3dd_base::NAME_MAX_BYTES: usize = 64`, à côté de `is_name_segment` : la longueur maximale d'un nom de la grammaire commune (`commandes.md` §9.3), à un seul endroit pour toutes les crates ; écrite par le lot `reglages-L1`, son premier usager, dans `t3dd_base/src/label.rs` (seule retouche hors de sa crate) | §3.1, §4 |
| 2 | à trancher en P8b : avant toute source donnée par l'hôte, `WallClock::sample` rend l'époque marquée `given` comme une vraie date (amendement [`020-le-lot-web-target-des-crates-centrales`](020-le-lot-web-target-des-crates-centrales.md) point 1) ; un état distinct ou `utc()` qui rend `None` tant que rien n'est donné | §3.3 |
