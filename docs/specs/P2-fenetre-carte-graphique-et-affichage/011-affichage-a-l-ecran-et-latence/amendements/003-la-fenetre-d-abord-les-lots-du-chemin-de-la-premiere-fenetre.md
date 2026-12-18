# La fenêtre d'abord : les lots du chemin de la première fenêtre

Spec : [`001-mires-sommaire-et-validation.md`](../001-mires-sommaire-et-validation.md) · amendement 3 de cette spec.

**Précision (2026-11-29, DEC-258, décision du mainteneur)** : la fenêtre d'abord. Au §14, « attend la porte de P1 » ne vaut plus pour les lots du chemin de la première fenêtre que ce design possède : `entrees-L1`, `fenetre-L1`, `presentation-L1` et `exemple-L1`. Chacun part dès que ce qu'il emploie est fusionné dans `develop`, ou depuis la branche du lot dont il dépend une fois ce lot passé par un tour de relecture complète (il ne fusionne alors qu'après lui). Les autres lots de ce design attendent toujours la porte de P1. Rien d'autre ne change : chaque lot garde sa relecture complète, sa conformité et ses contrôles ; l'ordre et l'état de chaque lot du chemin sont dans `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`.
