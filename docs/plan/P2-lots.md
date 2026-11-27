# P2 — Lots de code : conduite

> Pour l'agent qui conduit le chantier. Les lots de P2 sont ceux du §14 de chaque design
> validé de P2 : **la table du design fait foi** pour le contenu, les fichiers, les
> dépendances et le critère de fin d'un lot. Ce document ne recopie pas ces tables : il
> tient la conduite (ce qui peut partir, et quand), l'état de chaque lot lancé, et les
> fichiers accordés en plus pendant un lot.

## Ce qui peut partir, et quand

- **Avant la porte de P1 (DEC-242)** : le code des seules crates-frontière de `gpu.md`,
  sur deux places de plus (un auteur, ou une relecture, qui compte pour deux) :
  `metal-pont-L1` d'abord (la seule que la machine de mesure exécute), puis
  `metal-pont-L2`, `vulkan-pont-L1`, `vulkan-pont-L2`, `d3d12-pont-L1`, `d3d12-pont-L2`.
  Ces crates n'emploient rien du moteur.
- **Tout le reste du code de P2** (`gpu-L1` et la suite, les réalisations, les modules)
  attend la porte de P1, et la fusion dans `develop` de ce que chaque lot emploie de P1
  (table du §14 de `gpu.md`).
- Une crate-frontière est inscrite dans `tools/frontieres-autorisees.txt` par l'agent qui
  conduit, le dossier fait (DEC-086) ; le rapport de chantier le dit. Le contrôle refuse une
  frontière dont le dossier n'existe pas : l'inscription se fait donc **sur la branche du
  lot**, par l'agent qui conduit, juste après le commit de l'auteur qui crée la crate (son
  squelette, sans aucun `unsafe`) ; l'auteur ne code qu'ensuite.
- Chaque lot suit la procédure entière : auteur, conformité courte, relecture complète
  jusqu'à un tour propre, conformité finale, contrôles, fusion dans `develop`.
- Une dépendance externe qui n'est pas déjà sur la machine ne se télécharge qu'avec l'accord
  du mainteneur : l'auteur travaille hors ligne et s'arrête s'il en manque une.

## Lots lancés

| Lot | Design | Fichiers accordés en plus de la ligne du design | État |
|-----|--------|--------------------------------------------------|------|
| `metal-pont-L1` | `gpu.md` §14 | sa ligne de `tools/crates.tsv` et la carte régénérée, dans le commit qui crée la crate (DEC-226) ; dans le `Cargo.toml` racine, les seules clés `objc2-metal` (ses options) et `objc2-quartz-core` ; `Cargo.lock` | lancé le 2026-11-27, en deux temps : le squelette de la crate, puis, la crate inscrite au fichier des frontières par l'agent qui conduit, le code |
