# 262 — `metal-pont-memoire`

- **Famille** : P2
- **État** : FUSIONNÉ, par `metal-L1`
- **Ce que c'est** : P2

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Ordre** : 2
- **Lot** : `metal-pont-memoire` (neuf, 2026-12-01 : `gpu.md` amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](../010-carte-graphique/amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 211, en brouillon ; la mémoire que tient la carte, lue sous Metal par `currentAllocatedSize` ; court, avant `metal-L1`)
- **Chantier** : P2
- **Ce qu'il attend** : la validation de la ligne 211 (DEC-233, après la conformité de l'amendement 10) ; `metal-pont-L1`, `metal-pont-empreinte` fusionnés
- **État** : **pris par le second temps de `metal-L1`** (`gpu.md` amendement [`026-ce-que-le-second-temps-de-metal-l1-attend-encore-instant`](../010-carte-graphique/amendements/026-ce-que-le-second-temps-de-metal-l1-attend-encore-instant.md) ligne 3, 2026-12-05, par exception dans la frontière : `crates/t3dd_metal_bridge/src/budget.rs` et sa ligne de `src/lib.rs`, l'essai `the_memory_the_card_holds_rises_with_a_buffer`) ; n'est pas lancé à part

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
