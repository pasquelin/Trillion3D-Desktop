# 193 — `build-liaison-dynamique`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : la liaison dynamique en développement : t3dd_dev_dylib, l'option dev-dynamic d'un jeu, le 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `build-liaison-dynamique`
- **Contenu** : la liaison dynamique en développement : `t3dd_dev_dylib`, l'option `dev-dynamic` d'un jeu, le réglage de build `dev.build.linking`, les filets contre le jeu livré, l'étape `dynamic-link`
- **Fichiers possédés** : `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](../008-modules-et-compilation/amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md) points 1 à 4, 8 et 10
- **Dépend de** : `core-L7b`, `core-LT6`, `core-L8` fusionnés ; **un seul lot d'outillage à la fois** sur `xtask/**`, `tools/check.sh`, `ci.yml` et la page des outils
- **Critère de fin** : `tools/check.sh dynamic-link` et `tools/check.sh` ; la série C-1 avant et après, publiée
- **Tests et bancs portés** : le texte `031-liaison-dynamique-en-developpement-et-ecarts-du-build.md` point 10 (a)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
