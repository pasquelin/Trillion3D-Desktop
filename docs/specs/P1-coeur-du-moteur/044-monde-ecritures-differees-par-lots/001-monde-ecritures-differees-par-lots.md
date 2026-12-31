# 044 — `ecs-L5`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : différé, CreationBatch et son origine (BatchOrigin, une entrée de journal par application 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Vague** : V11
- **Lots (≤ 5)** : `ecs-L5`, `scene-L8`, `reglages-L3`, `ordonnanceur-L6` (écriture), `commandes-L10`
- **Ce qui la débloque** : `ecs-L4` ; `commandes-L1` pour `commandes-L10`
- **Remarque** : `ecs-L5` attend aussi `ordonnanceur-L2` (troisième passe), déjà fusionné ; `reglages-L3` attend aussi `commandes-L1` (troisième passe), déjà fusionné ; `commandes-L10` (DEC-223) n'attend que `commandes-L1` et le gel des deux jeux d'intentions, et ne retient que `commandes-L9` : il prend la place libre de V11

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
