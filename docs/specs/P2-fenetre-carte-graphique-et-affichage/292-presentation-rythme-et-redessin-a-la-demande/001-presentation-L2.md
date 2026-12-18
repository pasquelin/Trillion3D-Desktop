# 292 — `presentation-L2`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : —

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/011-lots-lignes-de-tableau-lot.md`

- **Lot** : `presentation-L2`
- **Design** : `presentation.md` §14 (rythme, lien d'affichage, sources) ; reçoit de `frame-L4` le redessin à la demande et la cadence de fond par étage, avec `frame.output.redraw`, `frame.output.background_rate_hz` et les essais `on_demand_output_draws_nothing_at_rest`, `background_rate_applies_per_output` (`frame.md` amendement 17 point 165, amendement 21 point 28)
- **Fichiers accordés en plus de la ligne du design** : —
- **État** : **pas lancé** : attend `presentation-L1` ; `gpu.md` amendements 3 et 4 codés (seconde partie de `metal-pont-L1`, `gpu-L4`, `metal-L1`) ; `d3d12-L1`, `d3d12-L4`, `vulkan-L4` pour leurs sources ; `win32-pont-L1`, `android-pont-L1` ; `gpu-L8` pour le seul essai de perte de la carte ; `frame.md` amendement 21 point 46 (i) : l'essai `on_demand_output_draws_for_a_system_request` ; **reçoit de `presentation-L1`** (`presentation.md` amendement 24 point 9, inscrit par le conducteur le 2026-12-10) : `present_timing` pour Vulkan et Windows, et `OutputBoard::wake_handle()` demandé à `frame.md` ; et la surface refaite quand la carte de l'écran d'une fenêtre change (`presentation.md` §3.8, amendement 24 ligne 10 : l'événement d'un changement d'écran)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
