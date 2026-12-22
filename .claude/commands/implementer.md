---
description: Implémente un lot d'un design validé
argument-hint: <design> <lot>
---

Design et lot : $ARGUMENTS

1. Ouvre le fichier `*-sommaire-et-validation.md` du design, dans le dossier de sa spec (`docs/specs/P#-…/NNN-<design>/`). Si son bloc « Validation » ne porte pas
   `Statut : VALIDÉ`, **arrête-toi** : rien ne se code
   avant validation.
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
5. Pousse la branche du lot et lis son contrôle sur GitHub (`AGENTS.md`, « Les essais sur GitHub »).
6. Si tout passe, fusionne la branche du lot dans `develop` (DEC-079, DEC-089), mets `docs/specs/A-FAIRE-DANS-L-ORDRE.md` à jour dans le dossier principal et committe.
   Rends compte : la branche du lot et ses commits, fichiers touchés, tests, compte rendu
   de la relecture complète, écarts au design relevés sans être appliqués. Pousse
   ensuite `develop` (DEC-085, DEC-089) : jamais en force. La branche
   du lot, elle, est poussée par son auteur pour son contrôle sur GitHub.

L'implémenteur peut lire le source de l'app de référence pour comprendre, jamais pour faire pareil, et
aucun nom de l'app de référence n'entre dans le code. Si le design est muet sur un détail,
l'implémenteur écrit la précision dans son texte, sur sa branche ; la conformité la relit. Si le design est faux, il s'arrête et rend la main.
