# 300 — `presentation-L4`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : remis par fenetre-L1 (presentation.md amendement 22 point 4) : le profil de sortie d'un éc

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/011-lots-lignes-de-tableau-lot.md`

- **Lot** : `presentation-L4`
- **Design** : `presentation.md` §14 (caméra, reprojection, HDR)
- **Fichiers accordés en plus de la ligne du design** : **remis par `fenetre-L1`** (`presentation.md` amendement 22 point 4) : le profil de sortie d'un écran (la carte de l'écran, elle, est lue par `presentation-L1`) ; `HdrCaps` de `t3dd_platform` n'a ni `profiles` ni `DisplayInfo::adapter`
- **État** : **pas lancé** : attend `gpu-L4b`, `gpu-L5`, `presentation-L2`, `frame-presentation-tardive`, `metal-pont-L2`, `vulkan-pont-L2`, `d3d12-pont-L2`, les premiers lots de `render-graph.md` et `shaders-et-pipelines.md` ; l'écart de la caméra relue par la carte est accepté pour la porte (réponse 6)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
