# Designs — l'architecture Rust

Ce dossier est vide à dessein : aucun design n'a encore été écrit. Chaque chantier y
dépose les siens, un par système, selon `docs/regles/gabarits/design.md`.

## Règles

- Un design part des specs et des règles. Il est pensé pour Rust, sans reprendre le
  découpage de l'app de référence.
- Il contient obligatoirement : « Défauts évités » (les seize lignes), « Techniques
  appliquées » avec les notions tirées de Trillion3D, « Surface de commande » avec la
  table des réglages et, à partir de P3c, « Dans l'éditeur », « Alternatives rejetées »,
  « Découpage en lots », et un bloc « Validation » laissé vide.
- Il dit en quoi le système fait mieux que l'app de référence, mesure à l'appui, et ne lui emprunte
  aucun nom, ni directement ni à travers Trillion3D.
- **Aucun code n'est écrit dans une crate tant que son design ne porte pas
  `Statut : VALIDÉ`.** Seul le mainteneur écrit cette ligne.
- Un design validé ne se modifie que par amendement daté, qui redemande une validation.

## Cycle de vie

| Statut | Sens | Qui le pose |
|--------|------|-------------|
| `BROUILLON` | en cours de rédaction | architecte |
| `SOUMIS` | relu, en attente de validation | après relecture de conformité |
| `VALIDÉ` | le code peut commencer | **mainteneur uniquement**, dans le bloc « Validation » |
| `AMENDÉ` | modifié après validation, à revalider | architecte |

## Designs attendus

Trente-sept, répartis sur quinze chantiers. La liste et leur état sont dans
`docs/specs/000-etudes/suivi/ETAT.md` ; le contenu attendu de chacun est dans le brief de son chantier.

| Chantier | Designs |
|:---:|---------|
| P0 | `workspace.md` |
| P1 | `core.md`, `ordonnanceur.md`, `ecs.md`, `scene.md`, `frame.md`, `commandes.md`, `reglages.md` |
| P2 | `gpu.md`, `render-graph.md`, `shaders-et-pipelines.md`, `presentation.md` |
| P3 | `renderer.md`, `eclairage.md`, `upscaling.md`, `niveaux-de-rendu.md` |
| P3b | `interface-de-jeu.md`, `editeur.md` |
| P3c | `ombres.md`, `ciel-et-atmosphere.md`, `image-finale.md` |
| P4 | `assets.md`, `io-et-streaming.md` |
| P5 | `physique.md` |
| P6 | `monde.md` |
| P6b | `animation.md`, `audio.md` |
| P7 | `code-de-jeu.md`, `application-native.md` |
| P8 | `editeur-complet.md`, `mode-play.md` |
| P8b | `export-web.md` |
| P9 | `reseau.md` |
| P10 | `geometrie-virtualisee.md`, `ombres-virtuelles.md`, `illumination-globale.md`, `texturing-virtuel.md` |

Un architecte peut scinder un design trop gros en annexes ; chaque annexe a alors sa
propre validation, et les crates concernées pointent vers elle dans leur manifeste.

## Rangement en parties

Un design long garde son fichier `docs/design/<x>.md` comme **index** et range son texte, intact, dans le dossier `docs/design/<x>/` : le fichier garde l'en-tête, la table des parties, les sections que les contrôles lisent (§7, §8, `Statut`, bloc « Validation », lignes de la pile du §10), et pour chaque section déplacée son titre et le lien vers sa partie. Les amendements sont rangés un par fichier (`<x>/amendements/NNN.md` ; un amendement de plus de 45 Ko est coupé en suites `NNN-2.md`…, dont la table reprend l'en-tête de la table coupée) ; `<x>/amendements/README.md` donne une ligne par fichier, et la table du §15 de l'index y renvoie. Un renvoi « `<x>.md` §3.9 » ou « amendement 62 » se retrouve par l'index. Un amendement nouveau est un fichier neuf `NNN.md` et une ligne de plus dans `amendements/README.md` ; un agent ne lit que l'amendement cherché.
