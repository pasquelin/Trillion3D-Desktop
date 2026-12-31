# Terrain et végétation de Trillion3D

> **Notions, pas plafond (DEC-057).** Ce relevé décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Trillion3D évolue vite. La section 8 donne ses notions à peser et ses
> indices, à mesurer en natif. Relire Trillion3D et remettre ce relevé à jour avant de s'en servir
> (`docs/regles/11-trillion3d.md`, T3D-11).

Relevé de base pour le terrain, la végétation et le monde découpé de Trillion3D Desktop. Source : le moteur
(`Trillion3D-Motor`, dernier commit lu `4fa3b9d2d8`) et son éditeur (`Trillion3D-Editor`, dernier commit lu
`c44c2e38`, épinglé sur le moteur au commit `ddd6f045a0`), tous deux au 2026-11-16. Le LOD et le HLOD des
maillages relèvent de `021` (géométrie à détail infini), les niveaux de rendu et le groupe
`foliage` dans `369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` : ce relevé y renvoie et ne les refait pas.
Il décrit ce qui existe, avec ses valeurs, sans proposer d'architecture.

**Fait qui change tout : le terrain du moteur a une semaine.** Il est entré le 2026-11-10 (`d206c63ef0`), sa
collision le même jour, son herbe le 2026-11-11 (`f6e6dc2f21`), le module `terrain` le 2026-11-15 et le module
`foliage` le 2026-11-16. L'éditeur ne dessine ses terrains avec celui du moteur que depuis le 2026-11-12
(`9f608096`) ; avant, il découpait lui-même le relief en maillages compilés. Les valeurs ci-dessous ont peu de
mesures indépendantes.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-vue-d-ensemble.md](014-trillion3d-terrain-et-vegetation-vue-d-ensemble.md) | 411 | 1. Vue d'ensemble … 6.3 Actions exposées aux agents |
| [02-7-journal-des-difficultes.md](015-trillion3d-terrain-et-vegetation-journal-des-difficultes.md) | 253 | 7. Journal des difficultés … 11.2 Sources lues |
| [03-12-herbe-2026-12-15.md](016-trillion3d-terrain-et-vegetation-herbe-2026-12-15.md) | 78 | 12. L'herbe, état du 2026-12-15 (l'herbe existante, les défauts à éviter, l'architecture visée) |

## Mise à jour du 2026-12-18 (recherche publique)

Ce bloc ne relit pas le moteur web (dernière lecture : 2026-11-16, T3D-11). Il dit ce que les articles publics lus le 2026-12-18 confirment ou changent dans les notions ci-dessus. Les liens des sources sont dans la partie 020 (« État de l'art »).

| Notion de Trillion3D | Ce que dit la recherche publique | Marque | À peser dans |
|---|---|---|---|
| Niveau choisi par erreur en pixels (1 pixel par défaut), jointures par effondrement sur le niveau d'arête | même famille que la coupe par erreur d'écran des quadtrees publiés ; le raccord par fondu des sommets existe aussi (Hoppe 2004, brevet expiré selon sa page) | source | 024 |
| Hauteurs en flottants 32 bits | les présentations publiques rangent 16 bits par tuile avec une copie 32 bits pour la physique ; Jolt range par bloc avec une plage propre, donc « 16 bits = maximum de Jolt » (015, 8.1) ne veut pas dire un pas fixe | source | 023 |
| Poids par octet et par couche | les présentations publiques vont vers une carte d'indices de matière + une texture virtuelle | source | 024 |
| Pas de vent de végétation (3.8) | un champ unique : un vecteur, du bruit, des tourbillons ; T-MON-13 | source | 026 |
| Splines gardées dans le document, réappliquées | même principe que Bruneton 2008 : la spline est une donnée, l'effet se recalcule par tuile | source | 025 |
| Herbe en pièces avec bandes de garde | le but du natif reste sans mémoire par brin et sans relecture | source | 027 |

