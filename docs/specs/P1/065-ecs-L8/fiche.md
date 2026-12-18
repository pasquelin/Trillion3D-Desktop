# 065 — `ecs-L8`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : commandes, WorldRead/WorldAccess implémentés, réglages (dont ecs.authority.check ; DEC-236

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1/00-tableaux-des-lots/02-01-2-ordre-de-lancement.md`

- **Vague** : V19
- **Lots (≤ 5)** : `ecs-L8`, `commandes-L6`, `frame-L7`, `scene-L7`
- **Ce qui la débloque** : `core-L7b`, `scene-L10`, `reglages-L3`, `levee-project`, `commandes-L4d`
- **Remarque** : trois lots dans `examples/p1-simulation`, chacun ses fichiers ; `commandes-L6` attend `scene-L10` (`t3dd merge-driver`) ; une place libre

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-etudes/suivi/ETAT*`)
