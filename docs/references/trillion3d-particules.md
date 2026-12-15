# Particules et effets visuels de Trillion3D

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Le mainteneur corrige en ce moment ce que Trillion3D tenait d'un moteur
> tiers : des noms, des valeurs par défaut, des architectures (DEC-037). Ce que les documents ou le code
> rapportent à ce moteur ne se reprend pas ; ce dont l'origine n'est pas établie est un indice, à mesurer. Relire Trillion3D et remettre cette étude à jour avant de s'en servir
> (`docs/regles/11-trillion3d.md`, T3D-11).

Étude de référence pour le futur design des particules de Trillion3D Desktop. Sources : le moteur
(`Trillion3D-Motor`, dernier commit lu `4fa3b9d2d8`) et son éditeur (`Trillion3D-Editor`, dernier commit
lu `c44c2e38`), tous deux du 2026-11-16. Le document décrit ce qui existe, avec ses valeurs, puis relève le
journal des difficultés. Il ne propose aucune architecture. Les chemins sont relatifs à la racine du moteur
ou de l'éditeur. Les documents du moteur sur les particules rapportent presque chaque mécanisme à un moteur
tiers (« comme le fait… ») : cette étude range ces rapports en section 9 et ne les prend pas pour des
faits sur Trillion3D.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-vue-d-ensemble.md](trillion3d-particules/01-1-vue-d-ensemble.md) | 432 | 1. Vue d'ensemble … 7. Édition |
| [02-8-journal-des-difficultes.md](trillion3d-particules/02-8-journal-des-difficultes.md) | 404 | 8. Journal des difficultés … 12.2 Sources lues |
