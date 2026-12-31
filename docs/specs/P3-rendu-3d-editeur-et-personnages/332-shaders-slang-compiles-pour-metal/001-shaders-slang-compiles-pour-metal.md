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
- **Attend** : `shader-L1` ; `bench-prep-shaders-metal` publié ; `core-lancements-ponctuels` ; l'amendement de précision de `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev.md) ; il **n'attend plus** d'amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` sur les essais sans carte (ils vont sous le garde `sealed-draw`) ; la part DXIL attend la question 7
- **Sans le mainteneur ?** : oui pour Metal et Vulkan

## Le choix de la chaîne vers Metal

- Le banc de la ligne 234 (spec 324) compare les chaînes admises sans GPU : temps de compilation, AIR, instructions, disposition des données, shaders de tuile.
- **Choix du mainteneur (2026-12-21) :** ce lot mesure la vitesse sur le GPU de chaque chaîne admise, sur les mêmes shaders, puis choisit la chaîne. Les perdantes sont retirées après ce choix. La vitesse réelle prime.
- **Deux faits du banc à peser :** la chaîne 1 ne redonne pas toujours les mêmes octets, et rien ne la rend stable (EX-4, demande 324) ; la chaîne 2 sert donc par défaut jusqu'au choix ; les chaînes 1 et 2 donnent 48 octets au bloc de données poussées, et la chaîne 3 en donne 28.
- La chaîne 4 n'est pas mesurée. Elle attend la question 7.

## Rapport

Lots `shader-build` et `shader-build-suite`, fusionnés le 2026-12-22. La spec n'est pas finie : sa mesure attend.

- **Fait** : les shaders Slang sont compilés et signés pour Metal. Les shaders d'essai suivent le mode de calcul que leur manifeste demande.
- **Suite** : une variante peut rester hors du jeu livré (`development_only`, R6.16) ; un Mac sans les outils de Metal écarte Metal seul (R6.17) ; `shader_build.failed` sort une fois par travail sans ses paquets (R6.18), le cas de la demande 132 compris, corrigé depuis.
- **Relecture complète et conformité** : faites par un relecteur neuf pour chaque lot ; ses corrections sont dans le lot. L'auteur a lu les corrections du premier lot et n'y voit aucun écart à la spec.
- **Fichiers hors de la ligne du plan** : R6.13 les couvre.
- **Essais** : sous Linux, réunis avec les corrections de la demande 114, tous passent sauf un, qui est la demande 126 et ne vient pas de ce lot. Sous macOS, avant ces corrections, huit essais échouent : ils sont dans la demande 120. Les deux demandes sont fermées.
- **Non essayé** : `spirv-val` réel, un paquet Vulkan sur une carte, Direct3D 12.
- **À mesurer** : les chaînes vers Metal (`bench/shaders-chaines-metal`), sur une machine au calme. Les chaînes perdantes partent ensuite (R6.6).

Reprise du 2026-12-31, lot `shaders-metal` :

- **Comparaison au code** : chaque essai que le plan d'essais donne à `shader-build-L1` existe. Les commandes et les réglages absents du code appartiennent aux lots `shader-constantes`, `shader-archives`, `shader-rechargement` et `shader-rust`.
- **Règle du banc** : à vitesse égale, elle prenait la première chaîne, `direct`, qui ne redonne pas toujours les mêmes octets (EX-4). Elle prend maintenant la chaîne par défaut, `metal_text`. Les seuils n'ont pas changé. Essai : `at_the_same_speed_the_way_by_default_is_chosen`, vu rouge avec la faute.
- **Essais du banc** : le contrôle `shader chains` de GitHub les joue maintenant. Il ne part pas seul sur cette branche : lance-le par `gh workflow run shader-chains.yml --ref <branche>`. Un nom inutilisé arrêtait son contrôle `clippy` : corrigé.
- **Chaîne par SPIR-V** : elle refuse un shader qui lit une texture (R6.6). La règle ne l'admet donc pas, même si elle donne moins d'instructions.
- **Reste** : la mesure sur le Mac, puis le choix écrit du mainteneur, puis le retrait des chaînes perdantes et du banc. La part DXIL attend la question 7.
