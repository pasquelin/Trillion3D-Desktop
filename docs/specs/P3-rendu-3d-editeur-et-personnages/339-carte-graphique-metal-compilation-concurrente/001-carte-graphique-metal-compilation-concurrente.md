# 339 — `metal-concurrence-porte`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : la compilation concurrente maximale de Metal pendant une porte ; toute la machine pour pré

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md`

- **Ordre** : hors du chemin
- **Lot** : `metal-concurrence-porte`, `taches-pret-de-preparation` ; `metal-pipelines-asynchrones` (la forme asynchrone, mesurée contre le travail indivisible par B-GPU-7, la plus rapide gardée)
- **Design** : `010-carte-graphique/001-gpu-sommaire-et-validation.md` (précision 15.66 (archive) ligne 6), `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (précision 15.72, historique git)
- **Ce qu'il apporte à l'image** : la compilation concurrente maximale de Metal pendant une porte ; toute la machine pour préparer à l'écran de chargement (fils de préparation)
- **Attend** : leurs lignes (`taches-pret-de-preparation` après `core-porte-de-chargement`, `shader-L1` et `gpu-L6`) ; prérequis d'aucun lot du chemin
- **Sans le mainteneur ?** : oui

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
