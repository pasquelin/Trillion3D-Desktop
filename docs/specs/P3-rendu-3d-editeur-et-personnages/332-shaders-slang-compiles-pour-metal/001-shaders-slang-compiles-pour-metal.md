# 332 — `shader-build-L1`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : les shaders écrits en Slang, compilés pour Metal, signés par la clé de la machine

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md`

- **Ordre** : 4
- **Lot** : `shader-build-L1`
- **Design** : `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`
- **Ce qu'il apporte à l'image** : les shaders écrits en Slang, compilés pour Metal, signés par la clé de la machine
- **Attend** : `shader-L1` ; `bench-prep-shaders-metal` publié ; `core-lancements-ponctuels` ; l'amendement de précision de `workspace.md` amendement [`052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev.md) ; il **n'attend plus** d'amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` sur les essais sans carte (ils vont sous le garde `sealed-draw`) ; la part DXIL attend la question 7
- **Sans le mainteneur ?** : oui pour Metal et Vulkan

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
