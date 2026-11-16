# Specs — ce que fait Unreal

<!-- Fichier produit par tools/gen-index-specs.sh : modifier le script, pas ce fichier. -->

> Une spec décrit, en mots propres, ce que fait un système d'Unreal Engine 5.8, ce qu'il
> coûte et ce qu'il fait mal. Elle ne contient ni code, ni nom de fichier, ni nom de
> symbole Unreal. Elle ne conçoit rien : la conception est dans `docs/design/`.
> Règles : `docs/regles/01-lire-specifier-concevoir.md`. Gabarit : `docs/gabarits/spec.md`.

## D'où viennent ces specs

Elles ont été rédigées le 2026-11-16, pendant la préparation du dépôt (DEC-003), par des
agents lecteurs sur le modèle Sonnet (DEC-006), un agent par spec, à partir du source
d'Unreal 5.8. Les huit specs de P1 et P2 ont reçu une seconde passe de lecture pour lever
les lacunes de la première. Les trois specs de P6b ont été ajoutées après la décision
DEC-022.

Toutes sont au statut **BROUILLON** : elles ont passé le contrôle automatique
(`tools/check-conformite.sh`) mais aucune relecture humaine. Chaque chantier commence par
relire les siennes.

## Index

| Spec | Chantier | Préfixe | Défauts | dont graves | Exigences | Questions | `[à vérifier]` | Mots |
|------|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| [`modules-et-build`](modules-et-build.md) | P0 | `BLD-F#` | 11 | 4 | 12 | 8 | 9 | 4705 |
| [`core-memoire-conteneurs`](core-memoire-conteneurs.md) | P1 | `MEM-F#` | 14 | 3 | 16 | 10 | 5 | 7329 |
| [`core-taches-threads`](core-taches-threads.md) | P1 | `TSK-F#` | 20 | 6 | 17 | 13 | 3 | 9974 |
| [`core-boucle-de-frame`](core-boucle-de-frame.md) | P1 | `FRM-F#` | 14 | 4 | 14 | 10 | 7 | 8037 |
| [`core-modele-objet`](core-modele-objet.md) | P1 | `OBJ-F#` | 24 | 9 | 20 | 14 | 7 | 11040 |
| [`pilotage-et-automatisation`](pilotage-et-automatisation.md) | P1 | `AUT-F#` | 18 | 7 | 15 | 12 | 8 | 8720 |
| [`rhi`](rhi.md) | P2 | `RHI-F#` | 20 | 4 | 18 | 12 | 0 | 9404 |
| [`render-graph`](render-graph.md) | P2 | `RDG-F#` | 18 | 6 | 15 | 13 | 2 | 9259 |
| [`shaders-et-pipelines`](shaders-et-pipelines.md) | P2 | `SHD-F#` | 19 | 6 | 19 | 10 | 2 | 8424 |
| [`presentation-et-latence`](presentation-et-latence.md) | P2 | `LAT-F#` | 17 | 4 | 15 | 12 | 0 | 8570 |
| [`renderer-scene-et-culling`](renderer-scene-et-culling.md) | P3 | `SCN-F#` | 12 | 4 | 13 | 11 | 6 | 7023 |
| [`renderer-shading-et-eclairage`](renderer-shading-et-eclairage.md) | P3 | `SHG-F#` | 14 | 4 | 14 | 10 | 2 | 8606 |
| [`upscaling-temporel`](upscaling-temporel.md) | P3 | `TSR-F#` | 11 | 5 | 18 | 12 | 4 | 7933 |
| [`assets-registre-et-cook`](assets-registre-et-cook.md) | P4 | `AST-F#` | 13 | 6 | 22 | 12 | 9 | 7865 |
| [`assets-chargement-et-streaming`](assets-chargement-et-streaming.md) | P4 | `STR-F#` | 16 | 7 | 12 | 10 | 4 | 8171 |
| [`physique`](physique.md) | P5 | `PHY-F#` | 16 | 6 | 20 | 14 | 6 | 8280 |
| [`monde`](monde.md) | P6 | `WLD-F#` | 14 | 4 | 23 | 15 | 5 | 7873 |
| [`animation`](animation.md) | P6b | `ANI-F#` | 16 | 4 | 22 | 15 | 13 | 9717 |
| [`audio`](audio.md) | P6b | `AUD-F#` | 16 | 7 | 17 | 12 | 11 | 7497 |
| [`interface-en-jeu`](interface-en-jeu.md) | P6b | `GUI-F#` | 15 | 5 | 15 | 12 | 7 | 8249 |
| [`script-et-code-de-jeu`](script-et-code-de-jeu.md) | P7 | `SCR-F#` | 14 | 6 | 22 | 12 | 12 | 8591 |
| [`editeur`](editeur.md) | P8 | `EDT-F#` | 17 | 8 | 14 | 15 | 7 | 7067 |
| [`reseau`](reseau.md) | P9 | `NET-F#` | 14 | 5 | 21 | 14 | 3 | 7434 |
| [`geometrie-virtualisee`](geometrie-virtualisee.md) | P10 | `NAN-F#` | 11 | 4 | 15 | 15 | 6 | 8117 |
| [`ombres-virtuelles`](ombres-virtuelles.md) | P10 | `VSM-F#` | 12 | 4 | 13 | 12 | 5 | 7967 |
| [`illumination-globale`](illumination-globale.md) | P10 | `LUM-F#` | 15 | 6 | 15 | 12 | 3 | 7194 |
| [`texturing-virtuel`](texturing-virtuel.md) | P10 | `VTX-F#` | 14 | 3 | 14 | 12 | 3 | 8356 |
| **Total : 27 specs** | | | **415** | **141** | | | | **221402** |

`core.md` est le chapeau des specs de P1 : le brief impose ce nom. Il renvoie aux cinq
specs du chantier et en rassemble les défauts graves.

## Défauts constatés, par référence D1–D16

Nombre de défauts de spec qui citent chaque défaut du brief, et nombre de specs
concernées. Un défaut de spec peut citer plusieurs références.

| Référence | Défauts de spec | Specs concernées |
|:---:|:---:|:---:|
| D1 | 28 | 13 |
| D2 | 49 | 19 |
| D3 | 11 | 8 |
| D4 | 47 | 20 |
| D5 | 11 | 6 |
| D6 | 24 | 10 |
| D7 | 19 | 8 |
| D8 | 13 | 3 |
| D9 | 7 | 3 |
| D10 | 23 | 9 |
| D11 | 4 | 2 |
| D12 | 12 | 4 |
| D13 | 18 | 8 |
| D14 | 7 | 2 |
| D15 | 37 | 11 |
| D16 | 62 | 23 |
| hors liste | 117 | |

Les défauts « hors liste » sont des constats de lecture qui ne relèvent d'aucun des seize
points du brief. Ils sont légitimes : le design de leur système doit y répondre aussi.

## Comment lire une spec

| Si tu cherches… | Section |
|-----------------|:---:|
| le contrat que le moteur Rust devra offrir | 5 et 14 |
| un cas concret suivi de bout en bout | 4 |
| ce qui coûte, et pourquoi | 6, 7, 10 |
| ce qu'il ne faut pas reproduire | 11 et 12 |
| ce qu'Unreal fait bien | 13 |
| ce qui reste incertain | 15 |
| les actions à exposer comme commandes | 16 |

## Ce que valent ces specs

- **Ce sont des constats de lecture, pas des mesures.** Aucun chiffre de performance n'y
  est mesuré. Les valeurs citées sont des valeurs par défaut ou des seuils lus dans le
  source.
- **Elles sont incomplètes là où elles le disent.** La section 15 de chaque spec liste ce
  qui n'a pas été lu. Un `[à vérifier]` signale une affirmation non confirmée. La seconde
  passe a corrigé plusieurs affirmations de la première : il en reste probablement.
- **Une décision de design ne repose jamais sur un `[à vérifier]`.** L'architecte fait
  lever le doute d'abord (`docs/plan/carte-lecture-ue.md`, « Compléter une lecture »).
- **Les specs des chantiers lointains vieilliront** si Unreal ou le brief changent d'ici
  là : elles se relisent au début de leur chantier.
- **La plateforme lue en priorité est le Mac**, où le backend d'Unreal est moins complet
  qu'ailleurs. Plusieurs constats (file GPU unique, absence d'allocateur transitoire,
  plafond de workers) sont propres à cette plateforme.

## Trace de lecture

Chaque spec a une trace locale dans `.ue-ref/lecture/<systeme>.md` : fichiers lus,
symboles, ce qui reste à lire. Ce dossier n'est pas versionné et ne doit jamais l'être.
Il sert à reprendre une lecture sans tout relire.
