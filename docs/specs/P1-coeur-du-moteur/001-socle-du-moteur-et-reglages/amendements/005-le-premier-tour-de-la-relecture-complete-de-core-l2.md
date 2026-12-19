# Le premier tour de la relecture complète de `core-L2`

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 5 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : le premier tour de la relecture complète de
`core-L2`. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | la boîte transformée (M5) arrondissait son centre et sa demi-étendue chacun de son côté : la boîte rendue pouvait ne plus contenir la boîte de départ, même par l'identité (bas = 1 + 2⁻²³, haut = 1 + 2·2⁻²³ donne un bas plus haut), et le culling écarter un objet qui touche le bord | la boîte se calcule à partir des coins : pour chaque terme, le plus petit (ou le plus grand) des deux produits, ajoutés dans l'ordre de la transformation d'un point ; l'arrondi garde l'ordre, donc la boîte rendue contient chaque coin calculé ; une seule écriture, le noyau commun, pour la boîte seule (`Aabb::transformed`) comme pour la série, qui restent égales au bit près ; la boîte seule ne passe plus par glam : elle prend les séries de `wide` une ligne par voie, mêmes bits que la série, et sa vitesse se remesure à `bench/maths-enveloppe` (L9) ; une boîte vide (une borne basse au-dessus de la haute) reste vide ; bornes finies | §3.11.1, §3.11.2, §12 |
| 2 | `child_key(parent, index)` était la somme de la clé et du rang : les clés se recouvrent (`child_key(child_key(P, 1), 0) = child_key(P, 1)`), et un enfant tirerait les mêmes nombres que le premier de ses enfants | la clé d'un enfant mélange la clé du parent et le rang par un bloc de Philox, sur un **flux réservé aux clés enfants** (le dernier flux, `u64::MAX`), pour qu'elle ne soit jamais aussi un tirage du parent sur le flux 0 (relecture, tour 2), toujours sans état et identique sur toutes les architectures ; un test vérifie l'absence de recouvrement sur plusieurs générations | §3.16 point 2, §4, §12 |
| 3 | sous `deterministic`, les séries `f64` passaient à deux voies (`f64x2`), même celles qui ne font que des calculs voie par voie (`normalize_f64`, `relative_to_camera`) : plus lentes, sans rien gagner en exactitude | la largeur figée vaut pour ce dont le résultat dépend de la largeur (les réductions, comme les sommes) ; une série purement voie par voie garde sa largeur la plus rapide sous l'option, puisque ses bits ne changent pas ; la fixture `deterministic` le vérifie | §3.11.2, §3.12 (T-CPU-13), §12 |

Aucun `unsafe`, aucune dépendance nouvelle.
