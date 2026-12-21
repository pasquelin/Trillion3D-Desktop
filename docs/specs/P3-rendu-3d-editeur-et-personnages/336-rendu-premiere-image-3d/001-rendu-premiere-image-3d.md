# 336 — `rendu-L1`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : ce design

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md`

- **Ordre** : 6
- **Lot** : **`rendu-L1`**
- **Design** : ce design
- **Ce qu'il apporte à l'image** : **la première image 3D**
- **Attend** : tout ce qui précède, **sauf `noyaux-L1`** ; **avec `porte-chargement-modules`**
- **Sans le mainteneur ?** : oui (par ses dépendances)

## Ce que le lot attend, vérifié le 2026-12-21

Le contenu, les fichiers et le critère de fin sont dans la spec du rendu : [partie 011](../014-rendu-de-la-scene/011-decoupage-en-lots.md),
ligne `rendu-L1`, et [R2.11 à R2.20](../014-rendu-de-la-scene/003-architecture.md) (validées le 2026-12-21).

- Fusionnés : `geometrie-L1`, `graphe-L1`, `gpu-L5`, `gpu-L6`, `gpu-L7`, `metal-pont-dessin`, `metal-dessin`, `shader-L1`,
  `frame-consommateurs`, `frame-canaux-modules`, `porte-chargement-modules`.
- Pas fusionnés : `frame-graphe-remplace` (400), `graphe-sortie` (345), `bench-prep-shaders-metal` (324),
  `shader-build-L1` (332), `present-consommateurs` (401), `present-passe-finale` (335).
- Sans dossier ni ligne au plan : `gpu-besoins-du-rendu` (G-R3) et `gpu-empreinte` (G6).

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
