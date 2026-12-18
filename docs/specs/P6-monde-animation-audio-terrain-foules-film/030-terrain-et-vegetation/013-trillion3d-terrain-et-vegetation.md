# Terrain et végétation de Trillion3D

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Le mainteneur corrige en ce moment ce que Trillion3D tenait d'un moteur
> tiers pris pour référence : des noms, des valeurs par défaut, des architectures (DEC-037). Ce que
> le code ou les audits disent venir de l'app de référence ne se reprend pas ; la section 8 le distingue de ce que
> le mainteneur a réglé, mesuré ou corrigé lui-même (des notions à peser) et de ce dont l'origine
> n'est pas établie (des indices, à mesurer). Relire Trillion3D et remettre cette étude à jour avant de s'en servir
> (`docs/regles/11-trillion3d.md`, T3D-11).

Étude de référence pour le terrain, la végétation et le monde découpé de Trillion3D Desktop. Source : le moteur
(`Trillion3D-Motor`, dernier commit lu `4fa3b9d2d8`) et son éditeur (`Trillion3D-Editor`, dernier commit lu
`c44c2e38`, épinglé sur le moteur au commit `ddd6f045a0`), tous deux au 2026-11-16. Le LOD et le HLOD des
maillages sont dans `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/002-etudes-trillion3d-geometrie-et-lod.md`, les niveaux de rendu et le groupe
`foliage` dans `docs/specs/000-etudes/014-renderer-scene-et-culling/etudes/trillion3d-niveaux-de-rendu.md` : cette étude y renvoie et ne les refait pas.
Elle décrit ce qui existe, avec ses valeurs, sans proposer d'architecture.

**Fait qui change tout : le terrain du moteur a une semaine.** Il est entré le 2026-11-10 (`d206c63ef0`), sa
collision le même jour, son herbe le 2026-11-11 (`f6e6dc2f21`), le module `terrain` le 2026-11-15 et le module
`foliage` le 2026-11-16. L'éditeur ne dessine ses terrains avec celui du moteur que depuis le 2026-11-12
(`9f608096`) ; avant, il découpait lui-même le relief en maillages compilés. Les valeurs ci-dessous ont peu de
mesures indépendantes.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-vue-d-ensemble.md](014-trillion3d-terrain-et-vegetation-vue-d-ensemble.md) | 412 | 1. Vue d'ensemble … 6.3 Actions exposées aux agents |
| [02-7-journal-des-difficultes.md](015-trillion3d-terrain-et-vegetation-journal-des-difficultes.md) | 299 | 7. Journal des difficultés … 11.2 Sources lues |
| [03-12-audit-de-l-herbe-2026-12-15.md](016-trillion3d-terrain-et-vegetation-audit-de-l-herbe-2026-12-15.md) | 100 | 12. Audit de l'herbe du 2026-12-15 (l'herbe existante, une démo étudiée, l'architecture visée) |

## Mise à jour du 2026-12-18 (recherche : état de l'art et lecture croisée avec l'app de référence)

Ce bloc ne relit pas le moteur web (dernière lecture : 2026-11-16, T3D-11). Il dit ce que l'état de l'art du 2026-12-18 confirme ou change dans les notions ci-dessus. Détail et sources : `017-…` (terrain), `018-…` (végétation), `019-…` (réponses, brevets).

| Notion de Trillion3D | Ce que l'état de l'art dit | Marque | À peser dans |
|---|---|---|---|
| Niveau choisi par erreur en pixels (1 pixel par défaut), jointures par effondrement sur le niveau d'arête | même famille que la coupe par erreur d'écran des quadtrees de Far Cry 5 et de Call of Duty ; le raccord par fondu des sommets existe aussi (Hoppe 2004, brevet de Microsoft expiré selon sa page) | source | 017, 2.1 |
| Hauteurs en flottants 32 bits | les jeux publiés rangent 16 bits par tuile (Far Cry 5, Tsushima) avec une copie 32 bits pour la physique ; Jolt range par bloc avec une plage propre, donc « 16 bits = maximum de Jolt » (015, 8.3) ne veut pas dire un pas fixe | source | 017, 2.2 |
| Poids par octet et par couche | trois studios (Ubisoft, Activision, Sucker Punch) vont vers une carte d'indices de matière + une texture virtuelle | source | 017, 2.3 |
| Pas de vent de végétation (3.8) | un champ unique : un vecteur, du bruit, des « vorticles » (Tsushima) ; T-MON-13 | source | 018, 4 |
| Splines gardées dans le document, réappliquées | même principe que Bruneton 2008 et Asobo 2022 : la spline est une donnée, l'effet se recalcule par tuile | source | 017, 2.6 |
| Herbe en pièces avec bandes de garde | la meilleure référence publiée (Yōtei) relit encore des résultats sur le processeur ; le but du natif reste sans mémoire par brin et sans relecture | source | 018, 2 |
| Valeurs « d'origine à établir » (015, 8.3) | la lecture de l'app de référence (001, section 15) établit que plusieurs viennent d'elle ; à reclasser en 8.2 à la prochaine relecture du moteur web | source (lecture de 001) | 015, 8.3 |

