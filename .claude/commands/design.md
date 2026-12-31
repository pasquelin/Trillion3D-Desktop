---
description: Rédige un design à partir des specs, puis s'arrête à la porte STOP-design
argument-hint: <systeme>
---

Design demandé : $ARGUMENTS

1. Lis `docs/specs/A-FAIRE-DANS-L-ORDRE.md` et trouve le chantier de ce design. Vérifie que le chantier
   précédent est validé ; sinon arrête-toi (seule exception, DEC-240 : les designs de P2
   pendant la fin de P1).
2. Confie la rédaction au sous-agent `architecte` : le design dans le dossier de la spec (`docs/specs/P#-…/NNN-<systeme>/`, fichier `*-sommaire-et-validation.md` et ses parties), selon
   `docs/regles/gabarits/design.md`, à partir des specs listées dans le brief du chantier.
3. Confie la relecture au sous-agent `conformite`. Fais corriger les écarts bloquants et
   majeurs par l'architecte.
4. Lance `tools/check.sh conformity` (pendant une mesure : `target/debug/conformity-check --threads 1`, construit avant, sans Cargo).
5. Passe le statut du design à `SOUMIS`, mets `docs/specs/A-FAIRE-DANS-L-ORDRE.md` à jour, et **arrête-toi**.

Présente au mainteneur : les trois décisions les plus structurantes du design, les écarts
au brief, les questions ouvertes. Le bloc « Validation » reste vide : le mainteneur le remplit, ou l'agent qui conduit pour une spec RELUE, par délégation (`docs/regles/19-conduire-le-travail.md`).
