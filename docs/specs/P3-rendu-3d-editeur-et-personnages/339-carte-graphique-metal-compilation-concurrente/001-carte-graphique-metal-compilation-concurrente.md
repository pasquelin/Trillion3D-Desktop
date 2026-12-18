# 339 — `metal-concurrence-porte`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : la compilation concurrente maximale de Metal pendant une porte ; toute la machine pour pré

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/019-renderer-decision-004-3-mettre-a-jour-son-14-1.md`

- **Ordre** : hors du chemin
- **Lot** : `metal-concurrence-porte`, `taches-pret-de-preparation` ; `metal-pipelines-asynchrones` (la forme asynchrone, mesurée contre le travail indivisible par B-GPU-7, la plus rapide gardée)
- **Design** : `gpu.md` (amendement 67 ligne 6), `ordonnanceur.md` (amendement 72)
- **Ce qu'il apporte à l'image** : la compilation concurrente maximale de Metal pendant une porte ; toute la machine pour préparer à l'écran de chargement (fils de préparation)
- **Attend** : leurs lignes (`taches-pret-de-preparation` après `core-porte-de-chargement`, `shader-L1` et `gpu-L6`) ; prérequis d'aucun lot du chemin
- **Sans le mainteneur ?** : oui

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
