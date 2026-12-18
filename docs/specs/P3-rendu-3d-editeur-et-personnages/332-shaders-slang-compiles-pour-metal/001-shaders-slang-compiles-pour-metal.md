# 332 — `shader-build-L1`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : les shaders écrits en Slang, compilés pour Metal, signés par la clé de la machine

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/019-renderer-decision-004-3-mettre-a-jour-son-14-1.md`

- **Ordre** : 4
- **Lot** : `shader-build-L1`
- **Design** : `shaders-et-pipelines.md`
- **Ce qu'il apporte à l'image** : les shaders écrits en Slang, compilés pour Metal, signés par la clé de la machine
- **Attend** : `shader-L1` ; `bench-prep-shaders-metal` publié ; `core-lancements-ponctuels` ; l'amendement de précision de `workspace.md` (amendement 53) ; il **n'attend plus** d'amendement de `workspace.md` sur les essais sans carte (ils vont sous le garde `sealed-draw`) ; la part DXIL attend la question 7
- **Sans le mainteneur ?** : oui pour Metal et Vulkan

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
