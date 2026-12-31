# 043 — `ecs-L4`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : changements, requêtes ; require_log_window (point d'accroche générique, DEC-136) ; seconde

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Vague** : V10
- **Lots (≤ 5)** : `ecs-L4`, `frame-L2`, `scene-L3`, `ordonnanceur-L5`, `core-LT4`
- **Ce qui la débloque** : `ordonnanceur-L3`, `L4`
- **Remarque** : `frame-L2` attend aussi `commandes-L1` (seconde passe), déjà fusionné

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
