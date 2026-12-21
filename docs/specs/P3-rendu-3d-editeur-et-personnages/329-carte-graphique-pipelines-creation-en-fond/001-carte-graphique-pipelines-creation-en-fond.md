# 329 — `gpu-L6`

- **Famille** : P3
- **État** : FAIT
- **Ce que c'est** : les types d'un pipeline, sa création en fond, le sceau vérifié par le moteur de référence

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md`

- **Ordre** : 2
- **Lot** : `gpu-L6`
- **Design** : `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
- **Ce qu'il apporte à l'image** : les types d'un pipeline, sa création en fond, le sceau vérifié par le moteur de référence
- **Attend** : `gpu-L3` (fusionné) ; **G-S2, G-S3, G-S8 (a) et G-S9 validés** (`gpu.md` amendement [`066-ce-que-shaders-et-pipelines-md-demande-a-la-couche-gpu-g-s1`](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/amendements/066-ce-que-shaders-et-pipelines-md-demande-a-la-couche-gpu-g-s1.md)) ; **`core-travail-de-fond`** (chaque création est un travail indivisible, amendement 67 ligne 7) ; **`metal-pont-dessin`** (il touche `src/lib.rs` et emploie `gpu.push_data_bytes`, amendement 65)
- **Sans le mainteneur ?** : oui

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
