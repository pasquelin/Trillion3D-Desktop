# La conformité de `core-L2`

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 6 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : la conformité de `core-L2`. Le statut et le
bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | les séries (`lanes::transform_points(m, points, out)` et les autres) n'avaient pas de retour : des longueurs d'entrée et de sortie différentes auraient planté | chaque série rend `Result<(), SeriesLengthError>` : une erreur rendue, jamais un plantage (règle 07) | §4 |
| 2 | le §4 ne nommait pas des ajouts publics que le design demande ailleurs | entrent au §4 : `Aabb::is_empty` et `draw::CHILD_KEY_STREAM` (amendement [`005-le-premier-tour-de-la-relecture-complete-de-core-l2`](005-le-premier-tour-de-la-relecture-complete-de-core-l2.md)), `lanes::sum_f32` et `sum_f64` (ordre fixe des réductions, §3.12), le module `transcendental` (le seul chemin des fonctions transcendantes, §3.12), `Vec4` et `Mat4` (la projection), les séries de M1 à M9 | §4 |
| 3 | le test qui compare le code machine des enveloppes à celui de glam (§3.11.4, §12 « enveloppes des maths sans coût ») n'était donné à aucun lot | il revient à `core-L9`, avec `bench/maths-enveloppe` : il compile les deux en release et compare, fonction témoin par fonction témoin | §12, §14 (L9) |
| 4 | sous `deterministic`, le signe d'un zéro pouvait différer entre ARM et x86 (`min`/`max`, somme des voies de `dot`) | sous l'option, un zéro rendu par ces opérations est ramené à +0 ; la fixture couvre une boîte qui passe par 0 sous une transformation à coefficient nul | §3.12, §12 |
