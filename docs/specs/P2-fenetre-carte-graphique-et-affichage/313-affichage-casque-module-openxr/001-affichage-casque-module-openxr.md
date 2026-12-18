# 313 — `xr-L1`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : —

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `xr-L1`
- **Design** : `presentation.md` §14 (module `xr` sous OpenXR, éteint par défaut ; amendement 2 : `t3dd-xr-frame` fil de présentation du casque, reprise bornée après `gpu.queue_busy`, réglage `xr.busy_retry_margin_permille`)
- **Fichiers accordés en plus de la ligne du design** : —
- **État** : **pas lancé** : attend `openxr-pont-L1`, `presentation-L2`, `vulkan-pont-xr`, `d3d12-pont-xr`, `gpu-L4` ; pas avant la première fenêtre (DEC-256, lecture de l'agent qui conduit), et après les retouches de la conformité de l'amendement 2 de `presentation.md`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
