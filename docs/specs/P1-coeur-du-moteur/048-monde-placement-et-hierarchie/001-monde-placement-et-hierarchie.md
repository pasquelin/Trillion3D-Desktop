# 048 — `ecs-L7`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : placement, hiérarchie, propagation ; Placement, ParentLink et GlobalPlacement déclarés pre

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **53** : 57
- **quatrième relecture : la marche liée se règle en pas, dans les deux sens, par le crochet de la paire (`LotChoice::NotYet`, redemandé à la fin de chaque lot de pas de l'autre piste) : l'autorité ne joue que des pas finis par le miroir, le miroir ne prend jamais plus de 2J pas d'avance, et la paire ne peut pas se bloquer (preuve dans `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15, test `pair_lockstep_never_deadlocks`) ; ne se photographie et ne se remet que ce qu'une rafale rejoue (les entités `Predicted`) ; aucune dépendance nouvelle** : huitième relecture : `GlobalPlacement` `predicted` et la propagation prédite (`ecs-L7`), la phase `react` gardée dans le graphe de resimulation, la publication qui suit un retour marquée téléportation, le plancher monté au dernier lot de création (`ecs-L10`, `ecs.rollback_before_load`) ; aucune dépendance nouvelle
- **`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15, §4, §12 ; `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.22 ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2** : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2, §14 ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15, §12

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
