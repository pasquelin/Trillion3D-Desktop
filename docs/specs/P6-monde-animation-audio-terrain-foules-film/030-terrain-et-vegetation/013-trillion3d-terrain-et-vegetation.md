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
