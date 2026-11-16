---
description: Implémente un lot d'un design validé
argument-hint: <design> <lot>
---

Design et lot : $ARGUMENTS

1. Ouvre `docs/design/<design>.md`. Si son bloc « Validation » ne porte pas
   `Statut : VALIDÉ`, ou si son en-tête porte `AMENDÉ`, **arrête-toi** : rien ne se code
   avant validation. Seule exception : `workspace` (P0), dispensé par DEC-013 ; le lot est
   alors une tâche numérotée de `docs/plan/P0-squelette.md`.
2. Vérifie que le design et ce dont le lot dépend sont committés sur `main` : l'arbre de
   travail du lot part de là. Sinon, arrête-toi et demande le commit au mainteneur.
   Confie le lot au sous-agent `implementeur`, lancé avec l'isolation par arbre de
   travail git (DEC-062), avec la liste des fichiers que le lot possède d'après la
   section « Découpage en lots ». Il committe sur la branche de son lot, jamais sur
   `main`.
3. Quand il a fini, confie la relecture au sous-agent `conformite`.
4. Lance `cargo fmt --all --check`, `cargo clippy --workspace --all-targets`,
   `cargo test --workspace` et `tools/check-conformite.sh` dans l'arbre du lot.
5. Mets `docs/plan/ETAT.md` à jour dans le dossier principal et rends compte : la branche
   du lot et ses commits, fichiers touchés, tests, écarts au design relevés sans être
   appliqués. Ne fusionne pas la branche dans `main` : le mainteneur le demande.

L'implémenteur peut lire le source Unreal pour comprendre, jamais pour faire pareil, et
aucun nom d'Unreal n'entre dans le code. Si le design est faux ou incomplet, on s'arrête
et on propose un amendement.
