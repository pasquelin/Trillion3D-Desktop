# 193 — `build-liaison-dynamique`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : la liaison dynamique en développement : t3dd_dev_dylib, l'option dev-dynamic d'un jeu, le 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/050-lots-lots-inscrits-le-2026-11-30-apr.md`

- **Id** : `build-liaison-dynamique`
- **Contenu** : la liaison dynamique en développement : `t3dd_dev_dylib`, l'option `dev-dynamic` d'un jeu, le réglage de build `dev.build.linking`, les filets contre le jeu livré, l'étape `dynamic-link`
- **Fichiers possédés** : `workspace.md` amendement 32 points 1 à 4, 8 et 10
- **Dépend de** : `core-L7b`, `core-LT6`, `core-L8` fusionnés ; **un seul lot d'outillage à la fois** sur `xtask/**`, `tools/check.sh`, `ci.yml` et la page des outils
- **Critère de fin** : `tools/check.sh dynamic-link` et `tools/check.sh` ; la série C-1 avant et après, publiée
- **Tests et bancs portés** : amendement 32 point 10 (a)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
