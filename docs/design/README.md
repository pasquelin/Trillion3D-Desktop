# Designs — l'architecture Rust

Ce dossier est vide à dessein : aucun design n'a encore été écrit. Chaque chantier y
dépose les siens, un par système, selon `docs/gabarits/design.md`.

## Règles

- Un design part des specs et des règles. Il est pensé pour Rust, sans reprendre le
  découpage d'Unreal.
- Il contient obligatoirement : « Défauts évités » (les seize lignes), « Techniques
  appliquées » avec les notions tirées de Trillion3D, « Surface de commande » avec la
  table des réglages, « Alternatives rejetées », « Découpage en lots », et un bloc
  « Validation » laissé vide.
- Il dit en quoi le système fait mieux qu'Unreal, mesure à l'appui, et ne lui emprunte
  aucun nom.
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

Trente-deux, répartis sur treize chantiers. La liste et leur état sont dans
`docs/plan/ETAT.md` ; le contenu attendu de chacun est dans le brief de son chantier.

| Chantier | Designs |
|:---:|---------|
| P0 | `workspace.md` |
| P1 | `core.md`, `ordonnanceur.md`, `ecs.md`, `frame.md`, `commandes.md`, `reglages.md` |
| P2 | `gpu.md`, `render-graph.md`, `shaders-et-pipelines.md`, `presentation.md` |
| P3 | `renderer.md`, `eclairage.md`, `upscaling.md`, `niveaux-de-rendu.md` |
| P4 | `assets.md`, `io-et-streaming.md` |
| P5 | `physique.md` |
| P6 | `monde.md` |
| P6b | `animation.md`, `audio.md`, `interface-de-jeu.md` |
| P7 | `code-de-jeu.md`, `application-native.md` |
| P8 | `editeur.md`, `mode-play.md` |
| P8b | `export-web.md` |
| P9 | `reseau.md` |
| P10 | `geometrie-virtualisee.md`, `ombres-virtuelles.md`, `illumination-globale.md`, `texturing-virtuel.md` |

Un architecte peut scinder un design trop gros en annexes ; chaque annexe a alors sa
propre validation, et les crates concernées pointent vers elle dans leur manifeste.
