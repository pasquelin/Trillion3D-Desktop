# 324 — `bench-prep-shaders-metal`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : la comparaison mesurée, sans GPU, des chaînes vers Metal admises (choix du mainteneur, 2026-12-21)

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md`

- **Ordre** : 1
- **Lot** : `bench-prep-shaders-metal`
- **Design** : `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` (B-GPU-8)
- **Ce qu'il apporte à l'image** : le choix mesuré de la chaîne vers Metal, parmi les chaînes admises
- **Attend** : un agent de mesures ; la chaîne (4), par DXC, attend la question 7
- **Sans le mainteneur ?** : oui, tout de suite

## Ce que ce banc mesure

- Ce banc compare les chaînes sur ce qu'elles produisent sans GPU : temps de compilation, AIR (forme intermédiaire de Metal), nombre d'instructions, disposition des données.
- Il ne mesure pas la vitesse des shaders sur le GPU.
- **Choix du mainteneur (2026-12-21) :** la vitesse sur le GPU se mesure à la ligne 235 ([Shaders : Slang compilés pour Metal](../332-shaders-slang-compiles-pour-metal)), quand le moteur sait créer un pipeline. Ce banc ne la mesure pas.
- **Choix du mainteneur (2026-12-21) :** ce banc ne choisit pas la chaîne. Les chaînes admises restent jusqu'à la ligne 235, qui mesure leur vitesse sur le GPU, puis choisit. La vitesse réelle prime.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
