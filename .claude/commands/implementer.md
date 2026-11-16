---
description: Implémente un lot d'un design validé
argument-hint: <design> <lot>
---

Design et lot : $ARGUMENTS

1. Ouvre `docs/design/<design>.md`. Si son bloc « Validation » ne porte pas
   `Statut : VALIDÉ`, ou si son en-tête porte `AMENDÉ`, **arrête-toi** : rien ne se code
   avant validation. Seule exception : `workspace` (P0), dispensé par DEC-013 ; le lot est
   alors une tâche numérotée de `docs/plan/P0-squelette.md`.
2. Vérifie que le design et ce dont le lot dépend sont committés sur `develop` : l'arbre de
   travail du lot part de là. Sinon, committe-les toi-même (DEC-079), sans toucher au bloc
   « Validation ».
   Confie le lot au sous-agent `implementeur`, lancé avec l'isolation par arbre de
   travail git (DEC-062), avec la liste des fichiers que le lot possède d'après la
   section « Découpage en lots ». Il committe sur la branche de son lot, jamais sur
   `develop` ni sur `main`.
3. Quand il a fini, lance `/full-review` dans l'arbre du lot, avec `--base` au commit de
   `develop` d'où le lot est parti (DEC-078). C'est toi qui le lances, jamais
   l'implémenteur. Les performances y sont prioritaires (DEC-080) : un défaut de
   performance relevé se corrige. Renvoie ses corrections à l'implémenteur, qui les
   vérifie et les committe sur sa branche.
4. Confie ensuite la relecture du code final au sous-agent `conformite`.
5. Lance `cargo fmt --all --check`, `cargo clippy --workspace --all-targets`,
   `cargo test --workspace` et `tools/check-conformite.sh` dans l'arbre du lot.
6. Si tout passe, fusionne la branche du lot dans `develop` (DEC-079, DEC-089), repasse les
   contrôles sur `develop`, mets `docs/plan/ETAT.md` à jour dans le dossier principal et committe.
   Rends compte : la branche du lot et ses commits, fichiers touchés, tests, compte rendu
   de la relecture complète, écarts au design relevés sans être appliqués. Pousse
   ensuite `develop` (DEC-085, DEC-089) : `develop` seulement, jamais une branche de lot,
   jamais en force.

L'implémenteur peut lire le source Unreal pour comprendre, jamais pour faire pareil, et
aucun nom d'Unreal n'entre dans le code. Si le design est faux ou incomplet, on s'arrête
et on propose un amendement.
