---
description: Déroule l'étape suivante d'un chantier, jusqu'à la prochaine porte STOP
argument-hint: P0 | P1 | P2 | P3 | P3b | P3c | P3d | P4 | P5 | P6 | P6b | P6c | P6d | P6e | P7 | P8 | P8b | P8c | P9 | P9b | P9c | P10 | P11
---

Chantier demandé : $ARGUMENTS

1. Lis `AGENTS.md`, `docs/specs/A-FAIRE-DANS-L-ORDRE.md` et le brief du chantier dans `docs/specs/P#-…/000-presentation-du-chantier/`.
2. Vérifie que le chantier précédent est validé (ordre : `docs/regles/15-plan-d-action.md`). S'il
   ne l'est pas, arrête-toi et dis-le. Seule exception (DEC-240) : les étapes de papier de P2
   (specs, designs, conformité, porte STOP-design) se déroulent pendant la fin de P1, et le
   code des seules crates-frontière de `gpu.md` part dès ce design validé (DEC-242).
3. Détermine l'étape suivante d'après `ETAT.md` et la section « Déroulé » du brief :
   relecture des specs et lectures à compléter, rédaction des designs, relecture de
   conformité, implémentation par lots, mesures, rapport.
   **P0 est un cas à part (DEC-013)** : il n'a pas de porte « design validé avant code ».
   Ses tâches se codent directement d'après le brief ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` consigne
   les choix et se remet avec le rapport. Donne à chaque implémenteur la consigne
   « Implémenter une tâche de P0 » de `docs/regles/12-lancer-les-agents.md`.
4. Confie chaque tâche au sous-agent du rôle correspondant (`lecteur-spec`, `architecte`,
   `conformite`, `implementeur`, `mesures`), en parallèle quand `docs/regles/12-lancer-les-agents.md`
   le permet. Jamais deux bancs en même temps ; jamais deux agents sur le même fichier.
   Lance chaque `implementeur` avec l'isolation par arbre de travail git (DEC-062) : un
   lot, un arbre, une branche `lot/…`, sur laquelle il committe. Un arbre part du dernier
   commit de `develop` (DEC-089) : si le design validé ou les briefs n'y sont pas committés,
   committe-les toi-même (DEC-079), sans toucher au bloc « Validation ».
5. Chaque livraison de code passe par `/full-review` (DEC-078). C'est toi qui le lances,
   pas l'agent qui a écrit le code : dans l'arbre du lot, avec `--base` au commit de
   `develop` d'où le lot est parti. Les performances y sont prioritaires (DEC-080) : un
   défaut de performance relevé se corrige, il ne se note pas. Renvoie les corrections à
   l'implémenteur, qui les vérifie et les committe sur sa branche, puis confie le code
   final au sous-agent `conformite`. Un banc que la relecture corrige est relancé avant le
   rapport.
6. Un lot qui a passé la relecture complète, la conformité et les contrôles se fusionne :
   fusionne sa branche dans `develop` toi-même, repasse les contrôles sur `develop`, mets
   `docs/specs/A-FAIRE-DANS-L-ORDRE.md` à jour, committe, pousse `develop` (DEC-085, DEC-089 : `develop`
   seulement, jamais en force), puis lance le lot suivant (DEC-079). Tu ne rends pas la main pour demander
   un commit, une fusion ou ce push.
7. À la fin du chantier, avant la porte, fusionne `develop` dans `main` et pousse `main`
   (DEC-089). Regarde la CI, corrige si elle échoue, écris son résultat dans le rapport.
8. Arrête-toi à la première porte STOP : mets `docs/specs/A-FAIRE-DANS-L-ORDRE.md` à jour et rends la main
   avec ce qui est fait, ce qui ne l'est pas, le compte rendu de chaque relecture
   complète, et ce que le mainteneur doit valider.

Tu ne franchis aucune porte. Tu n'écris jamais `Statut : VALIDÉ`. Aucun code dans une
crate dont le design n'est pas validé, hors des crates de P0. C'est toi, et non les
implémenteurs, qui portes leurs mises à jour dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.
