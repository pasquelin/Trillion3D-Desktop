# 300 — `presentation-L4`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : remis par fenetre-L1 (presentation.md amendement [`022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design`](../011-affichage-a-l-ecran-et-latence/amendements/022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design.md) point 4) : le profil de sortie d'un éc

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `presentation-L4`
- **Design** : `presentation.md` §14 (caméra, reprojection, HDR)
- **Fichiers accordés en plus de la ligne du design** : **remis par `fenetre-L1`** (`presentation.md` amendement [`022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design`](../011-affichage-a-l-ecran-et-latence/amendements/022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design.md) point 4) : le profil de sortie d'un écran (la carte de l'écran, elle, est lue par `presentation-L1`) ; `HdrCaps` de `t3dd_platform` n'a ni `profiles` ni `DisplayInfo::adapter`
- **État** : **pas lancé** : attend `gpu-L4b`, `gpu-L5`, `presentation-L2`, `frame-presentation-tardive`, `metal-pont-L2`, `vulkan-pont-L2`, `d3d12-pont-L2`, les premiers lots de `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` et `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` ; l'écart de la caméra relue par la carte est accepté pour la porte (réponse 6)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
