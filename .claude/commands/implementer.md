---
description: Implémente un lot d'un design validé
argument-hint: <design> <lot>
---

Design et lot : $ARGUMENTS

1. Ouvre `docs/design/<design>.md`. Si son bloc « Validation » ne porte pas
   `Statut : VALIDÉ`, **arrête-toi** : rien ne se code avant validation.
2. Confie le lot au sous-agent `implementeur`, avec la liste des fichiers que le lot
   possède d'après la section « Découpage en lots ».
3. Quand il a fini, confie la relecture au sous-agent `conformite`.
4. Lance `cargo fmt --all --check`, `cargo clippy --workspace --all-targets`,
   `cargo test --workspace` et `tools/check-conformite.sh`.
5. Mets `docs/plan/ETAT.md` à jour et rends compte : fichiers touchés, tests, écarts au
   design relevés sans être appliqués.

L'implémenteur peut lire le source Unreal pour comprendre, jamais pour faire pareil, et
aucun nom d'Unreal n'entre dans le code. Si le design est faux ou incomplet, on s'arrête
et on propose un amendement.
