# Études de l'app de référence (celles des systèmes sans spec écrite)

<!-- Fichier produit par la commande dev.spec_index.generate : modifier son gabarit, dans tools/conformity/templates/, pas ce fichier. -->

> Une spec décrit, en mots propres, ce que fait un système de l'app de référence, ce qu'il
> coûte et ce qu'il fait mal. Elle ne contient ni code, ni nom de fichier, ni nom de
> symbole de l'app de référence. Elle ne conçoit rien : la conception est dans les designs, les fichiers numérotés des dossiers de `docs/specs/<famille>/`.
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
| [`renderer-shading-et-eclairage`](015-renderer-shading-et-eclairage/001-etude-reference.md) | P3 | `SHG-F#` | 14 | 4 | 14 | 12 | 4 | 10634 |
| [`upscaling-temporel`](032-upscaling-temporel/001-etude-reference.md) | P3 | `TSR-F#` | 11 | 4 | 18 | 12 | 6 | 8194 |
| [`interface-en-jeu`](016-interface-en-jeu/001-etude-reference.md) | P3b | `GUI-F#` | 62 | 12 | 44 | 26 | 72 | 32203 |
| [`ombres-ciel-et-image`](024-ombres-ciel-et-image/001-etude-reference.md) | P3c | `IMG-F#` | 18 | 4 | 20 | 14 | 17 | 10591 |
| [`assets-registre-et-cook`](018-assets-registre-et-cook/001-etude-reference.md) | P4 | `AST-F#` | 25 | 6 | 43 | 24 | 36 | 19291 |
| [`assets-chargement-et-streaming`](017-assets-chargement-et-streaming/001-etude-reference.md) | P4 | `STR-F#` | 18 | 7 | 15 | 12 | 7 | 9542 |
| [`physique`](027-physique/001-etude-reference.md) | P5 | `PHY-F#` | 28 | 8 | 32 | 22 | 23 | 18975 |
| [`animation`](019-animation/001-etude-reference.md) | P6b | `ANI-F#` | 29 | 4 | 46 | 28 | 33 | 20822 |
| [`audio`](020-audio/001-etude-reference.md) | P6b | `AUD-F#` | 22 | 7 | 26 | 19 | 31 | 12398 |
| [`particules`](026-particules/001-etude-reference.md) | P6b | `PTC-F#` | 13 | 4 | 20 | 15 | 27 | 7886 |
| [`terrain-et-vegetation`](030-terrain-et-vegetation/001-etude-reference.md) | P6c | `TVG-F#` | 20 | 5 | 62 | 18 | 17 | 16701 |
| [`script-et-code-de-jeu`](029-script-et-code-de-jeu/001-etude-reference.md) | P7 | `SCR-F#` | 17 | 7 | 26 | 14 | 15 | 9816 |
| [`jeu-livre`](023-jeu-livre/001-etude-reference.md) | P7 | `LVR-F#` | 13 | 3 | 12 | 10 | 15 | 6446 |
| [`reseau`](028-reseau/001-etude-reference.md) | P9 | `NET-F#` | 22 | 6 | 42 | 25 | 16 | 16128 |
| [`geometrie-virtualisee`](021-geometrie-virtualisee/001-etude-reference.md) | P10 | `NAN-F#` | 14 | 5 | 19 | 17 | 10 | 9804 |
| [`ombres-virtuelles`](025-ombres-virtuelles/001-etude-reference.md) | P10 | `VSM-F#` | 12 | 4 | 13 | 12 | 5 | 8742 |
| [`illumination-globale`](022-illumination-globale/001-etude-reference.md) | P10 | `LUM-F#` | 27 | 8 | 23 | 16 | 7 | 12252 |
| [`texturing-virtuel`](031-texturing-virtuel/001-etude-reference.md) | P10 | `VTX-F#` | 16 | 3 | 14 | 14 | 2 | 9200 |
| **Total : 18 specs** | | | **381** | **101** | | | | **239625** |

`000-etudes/001-core/etude-reference.md` est le chapeau des specs de P1 : le brief impose ce nom. Il renvoie aux
specs du chantier et en rassemble les défauts graves.

## Défauts constatés, par référence D1–D16

Nombre de défauts de spec qui citent chaque défaut du brief, et nombre de specs
concernées. Un défaut de spec peut citer plusieurs références.

| Référence | Défauts de spec | Specs concernées |
|:---:|:---:|:---:|
| D1 | 12 | 8 |
| D2 | 29 | 10 |
| D3 | 9 | 5 |
| D4 | 29 | 14 |
| D5 | 5 | 3 |
| D6 | 12 | 10 |
| D7 | 20 | 9 |
| D8 | 2 | 2 |
| D9 | 8 | 4 |
| D10 | 18 | 7 |
| D11 | 3 | 2 |
| D12 | 19 | 3 |
| D13 | 21 | 9 |
| D14 | 1 | 1 |
| D15 | 21 | 7 |
| D16 | 70 | 17 |
| hors liste | 155 | |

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
