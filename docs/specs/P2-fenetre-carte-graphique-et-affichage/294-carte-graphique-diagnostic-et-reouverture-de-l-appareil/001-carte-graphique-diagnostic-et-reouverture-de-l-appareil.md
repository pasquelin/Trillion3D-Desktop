# 294 — `gpu-L8`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : —

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `gpu-L8`
- **Design** : `gpu.md` §14 (diagnostic : anneau de marqueurs, rapport de panne, blocage, appareil perdu et **réouverture**, captures)
- **Fichiers accordés en plus de la ligne du design** : —
- **État** : **pas lancé** ; **reçoit de `presentation-L1`** (`presentation.md` amendement [`024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement`](../011-affichage-a-l-ecran-et-latence/amendements/024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement.md), inscrit par le conducteur le 2026-12-10) : l'essai `present_rebuilds_its_stages_on_a_new_device`, qui attend le chemin de réouverture du module `gpu` ; et la réouverture de l'appareil demande le service du module `present` (il ne repasse plus à chaque lot faute d'appareil : sans cette demande, ses sorties attendent ; `presentation.md` amendement [`024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement`](../011-affichage-a-l-ecran-et-latence/amendements/024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement.md) ligne 11)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
