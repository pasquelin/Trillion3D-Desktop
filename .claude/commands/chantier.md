---
description: Déroule l'étape suivante d'un chantier, jusqu'à la prochaine porte STOP
argument-hint: P0 | P1 | P2 | P3 | P3b | P3c | P4 | P5 | P6 | P6b | P7 | P8 | P8b | P9 | P10
---

Chantier demandé : $ARGUMENTS

1. Lis `AGENTS.md`, `docs/plan/ETAT.md` et le brief du chantier dans `docs/plan/`.
2. Vérifie que le chantier précédent est validé (ordre : `docs/plan/plan-action.md`). S'il
   ne l'est pas, arrête-toi et dis-le.
3. Détermine l'étape suivante d'après `ETAT.md` et la section « Déroulé » du brief :
   relecture des specs et lectures à compléter, rédaction des designs, relecture de
   conformité, implémentation par lots, mesures, rapport.
   **P0 est un cas à part (DEC-013)** : il n'a pas de porte « design validé avant code ».
   Ses tâches se codent directement d'après le brief ; `docs/design/workspace.md` consigne
   les choix et se remet avec le rapport. Donne à chaque implémenteur la consigne
   « Implémenter une tâche de P0 » de `docs/agents/README.md`.
4. Confie chaque tâche au sous-agent du rôle correspondant (`lecteur-spec`, `architecte`,
   `conformite`, `implementeur`, `mesures`), en parallèle quand `docs/agents/README.md`
   le permet. Jamais deux bancs en même temps ; jamais deux agents sur le même fichier.
   Lance chaque `implementeur` avec l'isolation par arbre de travail git (DEC-062) : un
   lot, un arbre, une branche `lot/…`, sur laquelle il committe. Un arbre part du dernier
   commit de `main` : si le design validé ou les briefs n'y sont pas committés,
   arrête-toi et demande le commit au mainteneur. Tu ne fusionnes aucune branche de lot
   dans `main` sans sa demande.
5. Arrête-toi à la première porte STOP : mets `docs/plan/ETAT.md` à jour et rends la main
   avec ce qui est fait, ce qui ne l'est pas, et ce que le mainteneur doit valider.

Tu ne franchis aucune porte. Tu n'écris jamais `Statut : VALIDÉ`. Aucun code dans une
crate dont le design n'est pas validé, hors des crates de P0. C'est toi, et non les
implémenteurs, qui portes leurs mises à jour dans `docs/plan/ETAT.md`.
