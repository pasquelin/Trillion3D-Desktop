# Specs — ce que fait l'app de référence

<!-- Fichier produit par la commande dev.spec_index.generate : modifier son gabarit, dans tools/conformity/templates/, pas ce fichier. -->

> Une spec décrit, en mots propres, ce que fait un système de l'app de référence, ce qu'il
> coûte et ce qu'il fait mal. Elle ne contient ni code, ni nom de fichier, ni nom de
> symbole de l'app de référence. Elle ne conçoit rien : la conception est dans les dossiers `spec-technique/` de `docs/specs/`.
> Règles : `docs/regles/01-lire-specifier-concevoir.md`. Gabarit : `docs/regles/gabarits/spec.md`.

## D'où viennent ces specs

Elles ont été rédigées le 2026-11-16, pendant la préparation du dépôt (DEC-003), par des
agents lecteurs sur le modèle Sonnet (DEC-006), un agent par spec, à partir du source
de l'app de référence. Les huit specs de P1 et P2 ont reçu une seconde passe de lecture pour lever
les lacunes de la première. Les specs de l'animation, de l'audio et de l'interface ont été
ajoutées après la décision DEC-022.

Une relecture du 2026-11-16 a contrôlé un peu plus de deux cents de leurs affirmations
dans le source : six étaient fausses, une quinzaine imprécises. Elles sont corrigées,
avec les défauts et les exigences qui s'appuyaient dessus, et les termes internes
de l'app de référence qui s'y étaient glissés ont été remplacés par des descriptions neutres. C'est un
contrôle par échantillon : cinq à huit affirmations par spec, les défauts graves et les
chiffres d'abord.

Une relecture indépendante, le même jour, en a contrôlé 96 autres : une fausse, neuf
imprécises, et des manques que la section 15 de chaque spec annonce depuis. Une relecture
de conformité des corrections a ensuite fait reformuler les passages qui suivaient le
source de trop près, et dire pour chaque valeur par défaut si elle vient du code ou de la
configuration livrée.

Toutes restent au statut **BROUILLON** : elles ont passé le contrôle automatique
(`tools/check.sh conformity`) et cette relecture par agents, mais aucune relecture
humaine. Chaque chantier commence par relire les siennes.

Les specs `interface-en-jeu` et `editeur` servent le chantier P3b (DEC-063) ; `editeur`
sert aussi P8. Le chantier P3c (DEC-065) a sa spec, `ombres-ciel-et-image`, écrite le
2026-12-05, avant ses designs.

Le 2026-12-05, pour le chantier P6b, la spec `particules` a été écrite, et `animation` et `audio` ont été
complétées : leur section 15 ne garde que ce qui reste à lire.

Le 2026-12-05, pour le chantier P6c, la spec `terrain-et-vegetation` a été écrite (terrain, végétation, vent).

Le 2026-12-05, pour le chantier P7, la spec `jeu-livre` a été écrite (empaquetage, signature, symboles, démarrage d'un jeu livré) ; `script-et-code-de-jeu` et `modules-et-build` ont reçu un complément (entrées de jeu, sauvegarde ; rechargement en livraison, descripteurs).

## Index

| Spec | Chantier | Préfixe | Défauts | dont graves | Exigences | Questions | `[à vérifier]` | Mots |
|------|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [`modules-et-build`](../P1/008-modules-et-build/etude-reference.md) | P0 | `BLD-F#` | 11 | 4 | 13 | 9 | 6 | 6105 |
| [`core-memoire-conteneurs`](../P1/003-core-memoire-conteneurs/etude-reference.md) | P1 | `MEM-F#` | 14 | 2 | 16 | 10 | 2 | 8350 |
| [`core-taches-threads`](../P1/005-core-taches-threads/etude-reference.md) | P1 | `TSK-F#` | 20 | 6 | 17 | 14 | 2 | 13339 |
| [`core-boucle-de-frame`](../P1/002-core-boucle-de-frame/etude-reference.md) | P1 | `FRM-F#` | 14 | 3 | 14 | 10 | 3 | 9155 |
| [`core-modele-objet`](../P1/004-core-modele-objet/etude-reference.md) | P1 | `OBJ-F#` | 37 | 14 | 31 | 22 | 21 | 21673 |
| [`pilotage-et-automatisation`](../P1/007-pilotage-et-automatisation/etude-reference.md) | P1 | `AUT-F#` | 34 | 14 | 28 | 20 | 11 | 19173 |
| [`gpu`](../P2/010-gpu/etude-reference.md) | P2 | `RHI-F#` | 22 | 4 | 18 | 12 | 24 | 14819 |
| [`render-graph`](../P3/012-render-graph/etude-reference.md) | P2 | `RDG-F#` | 18 | 6 | 15 | 13 | 5 | 9887 |
| [`shaders-et-pipelines`](../P3/013-shaders-et-pipelines/etude-reference.md) | P2 | `SHD-F#` | 21 | 6 | 21 | 12 | 11 | 11523 |
| [`presentation-et-latence`](../P2/011-presentation-et-latence/etude-reference.md) | P2 | `LAT-F#` | 17 | 3 | 15 | 12 | 1 | 9020 |
| [`renderer-scene-et-culling`](../P3/014-renderer-scene-et-culling/etude-reference.md) | P3 | `SCN-F#` | 12 | 4 | 13 | 11 | 8 | 7727 |
| [`renderer-shading-et-eclairage`](../P3/015-renderer-shading-et-eclairage/etude-reference.md) | P3 | `SHG-F#` | 14 | 4 | 14 | 12 | 4 | 10634 |
| [`upscaling-temporel`](../P3c/032-upscaling-temporel/etude-reference.md) | P3 | `TSR-F#` | 11 | 4 | 18 | 12 | 6 | 8194 |
| [`interface-en-jeu`](../P6b/016-interface-en-jeu/etude-reference.md) | P3b | `GUI-F#` | 62 | 12 | 44 | 26 | 72 | 32203 |
| [`editeur`](../P3b/009-editeur/etude-reference.md) | P3b | `EDT-F#` | 92 | 19 | 117 | 75 | 203 | 59005 |
| [`ombres-ciel-et-image`](../P3c/024-ombres-ciel-et-image/etude-reference.md) | P3c | `IMG-F#` | 18 | 4 | 20 | 14 | 17 | 10591 |
| [`assets-registre-et-cook`](../P4/018-assets-registre-et-cook/etude-reference.md) | P4 | `AST-F#` | 25 | 6 | 43 | 24 | 36 | 19291 |
| [`assets-chargement-et-streaming`](../P4/017-assets-chargement-et-streaming/etude-reference.md) | P4 | `STR-F#` | 18 | 7 | 15 | 12 | 7 | 9542 |
| [`physique`](../P5/027-physique/etude-reference.md) | P5 | `PHY-F#` | 28 | 8 | 32 | 22 | 23 | 18975 |
| [`monde`](../P1/006-monde/etude-reference.md) | P6 | `WLD-F#` | 20 | 5 | 39 | 25 | 10 | 13882 |
| [`animation`](../P6b/019-animation/etude-reference.md) | P6b | `ANI-F#` | 29 | 4 | 46 | 28 | 33 | 20822 |
| [`audio`](../P6b/020-audio/etude-reference.md) | P6b | `AUD-F#` | 22 | 7 | 26 | 19 | 31 | 12398 |
| [`particules`](../P6b/026-particules/etude-reference.md) | P6b | `PTC-F#` | 13 | 4 | 20 | 15 | 27 | 7886 |
| [`terrain-et-vegetation`](../P6c/030-terrain-et-vegetation/etude-reference.md) | P6c | `TVG-F#` | 20 | 5 | 62 | 18 | 17 | 16701 |
| [`script-et-code-de-jeu`](../P7/029-script-et-code-de-jeu/etude-reference.md) | P7 | `SCR-F#` | 17 | 7 | 26 | 14 | 15 | 9816 |
| [`jeu-livre`](../P7/023-jeu-livre/etude-reference.md) | P7 | `LVR-F#` | 13 | 3 | 12 | 10 | 15 | 6446 |
| [`reseau`](../P9/028-reseau/etude-reference.md) | P9 | `NET-F#` | 22 | 6 | 42 | 25 | 16 | 16128 |
| [`geometrie-virtualisee`](../P10/021-geometrie-virtualisee/etude-reference.md) | P10 | `NAN-F#` | 14 | 5 | 19 | 17 | 10 | 9804 |
| [`ombres-virtuelles`](../P10/025-ombres-virtuelles/etude-reference.md) | P10 | `VSM-F#` | 12 | 4 | 13 | 12 | 5 | 8742 |
| [`illumination-globale`](../P10/022-illumination-globale/etude-reference.md) | P10 | `LUM-F#` | 27 | 8 | 23 | 16 | 7 | 12252 |
| [`texturing-virtuel`](../P10/031-texturing-virtuel/etude-reference.md) | P10 | `VTX-F#` | 16 | 3 | 14 | 14 | 2 | 9200 |
| **Total : 31 specs** | | | **713** | **191** | | | | **443283** |

`P1/001-core/etude-reference.md` est le chapeau des specs de P1 : le brief impose ce nom. Il renvoie aux
specs du chantier et en rassemble les défauts graves.

## Défauts constatés, par référence D1–D16

Nombre de défauts de spec qui citent chaque défaut du brief, et nombre de specs
concernées. Un défaut de spec peut citer plusieurs références.

| Référence | Défauts de spec | Specs concernées |
|:---:|:---:|:---:|
| D1 | 35 | 14 |
| D2 | 58 | 20 |
| D3 | 13 | 9 |
| D4 | 60 | 23 |
| D5 | 13 | 7 |
| D6 | 30 | 13 |
| D7 | 26 | 11 |
| D8 | 15 | 4 |
| D9 | 8 | 4 |
| D10 | 39 | 13 |
| D11 | 9 | 3 |
| D12 | 23 | 4 |
| D13 | 32 | 12 |
| D14 | 9 | 4 |
| D15 | 48 | 13 |
| D16 | 101 | 28 |
| hors liste | 297 | |

Les défauts « hors liste » sont des constats de lecture qui ne relèvent d'aucun des seize
points du brief. Ils sont légitimes : le design de leur système doit y répondre aussi.

## Comment lire une spec

| Si tu cherches… | Section |
|-----------------|:---:|
| le contrat que le moteur Rust devra offrir | 5 et 14 |
| un cas concret suivi de bout en bout | 4 |
| ce qui coûte, et pourquoi | 6, 7, 10 |
| ce qu'il ne faut pas reproduire | 11 et 12 |
| ce que l'app de référence fait bien | 13 |
| ce qui reste incertain | 15 |
| les actions à exposer comme commandes | 16 |

## Ce que valent ces specs

- **Ce sont des constats de lecture, pas des mesures.** Aucun chiffre de performance n'y
  est mesuré. Les valeurs citées sont des valeurs par défaut ou des seuils lus dans le
  source.
- **Elles sont incomplètes là où elles le disent.** La section 15 de chaque spec liste ce
  qui n'a pas été lu. Un `[à vérifier]` signale une affirmation non confirmée. Chaque
  passe a corrigé des affirmations de la précédente : il en reste probablement, et une
  affirmation non contrôlée n'est pas une affirmation confirmée.
- **Les specs de l'interface et de l'éditeur sont les plus incomplètes.** Leur section 15
  liste ce qui reste à lire avant les designs de P3b : saisie de texte, menus,
  glisser-déposer, arbres, panneaux ancrables, arbre de scène, gizmos, vues multiples.
- **Une décision de design ne repose jamais sur un `[à vérifier]`.** L'architecte fait
  lever le doute d'abord (`docs/regles/carte-lecture-reference.md`, « Compléter une lecture »).
- **Les specs des chantiers lointains vieilliront** si de l'app de référence ou le brief changent d'ici
  là : elles se relisent au début de leur chantier.
- **La plateforme lue en priorité est le Mac**, où le backend de l'app de référence est moins complet
  qu'ailleurs. Plusieurs constats (file GPU unique, absence d'allocateur transitoire,
  plafond de workers) sont propres à cette plateforme.

## Trace de lecture

Chaque spec a une trace locale dans `.ue-ref/lecture/<systeme>.md` : fichiers lus,
symboles, ce qui reste à lire. Ce dossier n'est pas versionné et ne doit jamais l'être.
Il sert à reprendre une lecture sans tout relire.
