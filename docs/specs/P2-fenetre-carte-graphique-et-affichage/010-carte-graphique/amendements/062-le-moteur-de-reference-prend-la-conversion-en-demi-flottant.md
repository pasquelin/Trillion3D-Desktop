# Le moteur de référence prend la conversion en demi-flottant du socle

Spec : [`001-gpu-sommaire-et-validation.md`](../001-gpu-sommaire-et-validation.md) · amendement 62 de cette spec.

**Précision, « Le moteur de référence prend la conversion en demi-flottant du socle »** — **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après la relecture complète du lot en deux tours, deux lectures de conformité et sa relecture des retouches de la seconde** (2026-12-14 ; pendant de `core.md` amendement [`082-t3dd-math-gagne-demi-flottants-octaedrique-normale-aire`](../../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/082-t3dd-math-gagne-demi-flottants-octaedrique-normale-aire.md) et de `renderer.md` amendement 1, point 13 ; **l'ordre avec `metal-dessin`** est réglé par l'amendement 62, point 15 (celui des deux lots qui fusionne en second reprend l'autre sur `src/reference/execute.rs` et son essai) ; **aucune promesse retirée** (DEC-264) ; aucun réglage, aucun code d'erreur, aucun `unsafe`, aucune dépendance externe neuve). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Une dépendance interne neuve, `t3dd_gpu` → `t3dd_math`** (socle vers socle, sans cycle), couverte par DEC-072 (les maths viennent du socle, et de là seulement). Elle n'apparaît dans aucune signature publique. | `crates/t3dd_gpu/Cargo.toml` |
| 2 | **La copie privée de la conversion en demi-flottant est retirée** du moteur de référence (l'effacement d'une texture de demi-flottants) : il appelle `t3dd_math::half::to_half`, qui donne les mêmes bits ; son essai part avec la conversion dans `t3dd_math`. Fait par l'exception de fichier nommée de `geometrie-L1` (`renderer.md` amendement 1, point 13), à valider par l'agent qui conduit. | `crates/t3dd_gpu/src/reference/execute.rs`, `execute/tests.rs` |
