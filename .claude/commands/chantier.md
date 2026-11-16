---
description: Déroule l'étape suivante d'un chantier, jusqu'à la prochaine porte STOP
argument-hint: P0 | P1 | … | P6 | P6b | P7 | P8 | P8b | P9 | P10
---

Chantier demandé : $ARGUMENTS

1. Lis `AGENTS.md`, `docs/plan/ETAT.md` et le brief du chantier dans `docs/plan/`.
2. Vérifie que le chantier précédent est validé (ordre : `docs/plan/plan-action.md`). S'il
   ne l'est pas, arrête-toi et dis-le.
3. Détermine l'étape suivante d'après `ETAT.md` et la section « Déroulé » du brief :
   relecture des specs, rédaction des designs, relecture de conformité, implémentation
   par lots, mesures, rapport.
4. Confie chaque tâche au sous-agent du rôle correspondant (`lecteur-spec`, `architecte`,
   `conformite`, `implementeur`, `mesures`), en parallèle quand `docs/agents/README.md`
   le permet. Jamais deux bancs en même temps ; jamais deux agents sur le même fichier.
5. Arrête-toi à la première porte STOP : mets `docs/plan/ETAT.md` à jour et rends la main
   avec ce qui est fait, ce qui ne l'est pas, et ce que le mainteneur doit valider.

Tu ne franchis aucune porte. Tu n'écris jamais `Statut : VALIDÉ`. Aucun code dans une
crate dont le design n'est pas validé.
