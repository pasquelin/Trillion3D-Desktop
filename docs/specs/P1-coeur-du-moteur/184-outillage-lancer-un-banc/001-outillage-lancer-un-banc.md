# 184 — `outils-lancer-un-banc`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un banc se lance par l'outil, avec ses réglages (008-modules-et-compilation/001-workspace-sommaire-et-validation.md amendement [`022-conformite-courte-de-levee-tooling`](../008-modules-et-compilation/amendements/022-conformite-courte-de-levee-tooling.md) point 2) : la 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `outils-lancer-un-banc`
- **Contenu** : **un banc se lance par l'outil, avec ses réglages** (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`022-conformite-courte-de-levee-tooling`](../008-modules-et-compilation/amendements/022-conformite-courte-de-levee-tooling.md) point 2) : la commande `dev.bench.run` lance un banc avec les réglages `dev.bench.*` résolus (défaut, projet, session), passés par leurs variables ; `dev.bench.cooldown_seconds` et `dev.bench.clock_step_changes` ont ainsi leur lecteur
- **Fichiers possédés** : `xtask/src/**` (la commande), `docs/help/en/tools/workspace-tools.md`
- **Dépend de** : `levee-tooling` fusionné
- **Critère de fin** : un réglage écrit au fichier du projet arrive au banc lancé ; un seul banc à la fois
- **Tests et bancs portés** : **FUSIONNÉ le 2026-12-11** (`e4c3922be`) : `dev.bench.run` ; `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`038-dev-bench-run-lancer-un-banc`](../008-modules-et-compilation/amendements/038-dev-bench-run-lancer-un-banc.md) validé (DEC-233) ; cinq tours de la relecture complète, conformité, contrôle complet

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
