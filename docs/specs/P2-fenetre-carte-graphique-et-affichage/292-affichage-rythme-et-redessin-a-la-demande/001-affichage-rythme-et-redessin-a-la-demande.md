# 292 — `presentation-L2`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : —

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `presentation-L2`
- **Design** : `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §14 (rythme, lien d'affichage, sources) ; reçoit de `frame-L4` le redessin à la demande et la cadence de fond par étage, avec `frame.output.redraw`, `frame.output.background_rate_hz` et les essais `on_demand_output_draws_nothing_at_rest`, `background_rate_applies_per_output` (`002-boucle-d-image/010-reglages.md` A17.165, `002-boucle-d-image` A21.28)
- **Fichiers accordés en plus de la ligne du design** : —
- **État** : **pas lancé** : attend `presentation-L1` ; `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive) et §15.4 codés (seconde partie de `metal-pont-L1`, `gpu-L4`, `metal-L1`) ; `d3d12-L1`, `d3d12-L4`, `vulkan-L4` pour leurs sources ; `win32-pont-L1`, `android-pont-L1` ; `gpu-L8` pour le seul essai de perte de la carte ; `002-boucle-d-image/005-scene-immobile-et-latence.md` et `002-boucle-d-image/008-api-publique.md` A21.46 (i) : l'essai `on_demand_output_draws_for_a_system_request` ; **reçoit de `presentation-L1`** (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement` (archive) point 9, inscrit par le conducteur le 2026-12-10) : `present_timing` pour Vulkan et Windows, et `OutputBoard::wake_handle()` demandé à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; et la surface refaite quand la carte de l'écran d'une fenêtre change (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.8, `002-boucle-d-image/001-frame-sommaire-et-validation.md` A24 ligne 10 : l'événement d'un changement d'écran)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
