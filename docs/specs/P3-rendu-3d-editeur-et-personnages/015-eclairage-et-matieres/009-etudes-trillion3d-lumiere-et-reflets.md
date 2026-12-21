# Trillion3D : la lumière, les ombres, l'illumination globale et les reflets

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Le mainteneur corrige en ce moment ce que Trillion3D tenait
> de l'app de référence : des noms, des valeurs par défaut, l'architecture de la lumière indirecte et
> des ombres (DEC-037). Ces points ne se reprennent pas. Relire Trillion3D et remettre
> cette étude à jour avant de s'en servir (`docs/regles/11-trillion3d.md`, T3D-11).

Fiche de référence pour les designs `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md` et `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md`. Elle décrit ce que fait Trillion3D (moteur du mainteneur, runtime WebGPU en TypeScript, compilateur d'assets en Rust), pour que les designs de Trillion3D Desktop pèsent ce qui s'y est appris sans rouvrir Trillion3D. Les noms de Trillion3D sont cités tels quels : ce sont des repères et la correspondance à l'export ; ils n'engagent pas Trillion3D Desktop, dont les noms l'emportent (DEC-060).

> **Trois classes, partout dans cette étude (décision du mainteneur du 2026-11-16).** Chaque élément de
> Trillion3D (nom, valeur, architecture, code) tombe dans une seule de ces classes, et l'étude dit laquelle.
> 1. **Établi repris de l'app de référence** : un commit, un commentaire ou un audit de Trillion3D le dit. Jamais repris
>    (DEC-071, T3D-10). Ce n'est pas un indice : la valeur native se mesure sans partir de celle-là.
> 2. **Origine à établir** : rien dans le source ne le dit. C'est un **indice permis**, un point de départ
>    possible, à mesurer avant tout usage (T3D-9). Cela ne se traite pas comme venu de l'app de référence.
> 3. **Du mainteneur** : il l'a mesuré, corrigé ou réglé lui-même. Une notion à peser (T3D-2).
>
> « Selon toute vraisemblance » n'est pas une classe : ou le source le dit (classe 1), ou il ne le dit pas
> (classe 2). Le § 12.0 donne la classe de chaque élément de lumière ; **pour les niveaux de rendu (noms,
> échelle), l'anticrénelage temporel, les sondes d'écran et leurs niveaux, et la résolution dynamique, la
> table 10.0 de l'étude des niveaux de rendu fait foi** (`trillion3d-niveaux-de-rendu.md`).

Trois mises en garde.

- **Filiation.** Les commentaires et les messages de commit de Trillion3D disent que la plupart des réglages de lumière ont « le défaut de la référence », c'est-à-dire d'un moteur tiers : l'app de référence. Les écarts volontaires sont déclarés « deviation » dans ses commentaires ; la section 9 les relève (classe 3). Les rangs des niveaux de rendu et leurs échelles de distance sont repris de cette même référence (classe 1, étude des niveaux de rendu, 10.0) ; les étiquettes `smooth`, `balanced`, `fine`, `max`, `cinematic` sont d'origine à établir (classe 2) et ce n'est pas à reprendre pour autant : Desktop a ses noms. Les noms cache de surface, cache de radiance, sondes écran, cartes d'ombre virtuelles sont établis venir de cette filiation : le contrôle de noms du mainteneur (commit `f5db77aa6f`, 16 novembre) les refuse parmi ceux qu'un autre moteur a forgés. Le § 12.0 la détaille élément par élément et dit ce qui ne se reprend pas (T3D-10). Voir Q-1.
- **Deux époques.** Du 14 au 16 septembre 2026, l'éclairage indirect était un proxy de triangles avec grille de sondes en harmoniques sphériques. Il a été remplacé fin octobre par l'architecture actuelle (de classe 1 : § 12.0). Cette fiche décrit l'actuelle ; l'ancienne n'apparaît que dans le journal des difficultés, parce qu'elle explique des choix.
- **Chiffres.** Tout chiffre de coût vient de `docs/AUDIT-PERF.md` ou du journal d'orchestration (récupéré par `git show`). Machine d'audit : Apple M2 Max, macOS, Node/Dawn, la même famille que la machine de référence de Trillion3D Desktop.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-vue-d-ensemble-d-une-frame.md](010-etudes-trillion3d-lumiere-et-reflets-vue-d-ensemble-d-une-frame.md) | 238 | 1. Vue d'ensemble d'une frame … 8. Réglages |
| [02-9-journal-des-difficultes.md](011-etudes-trillion3d-lumiere-et-reflets-journal-des-difficultes.md) | 99 | 9. Journal des difficultés … 11. Web ou natif |
| [03-12-propositions-pour-trillion3d-desk.md](012-etudes-trillion3d-lumiere-et-reflets-propositions-pour-trillion3d-desk.md) | 190 | 12. Propositions pour Trillion3D Desktop … 13. Limites de l'étude |
