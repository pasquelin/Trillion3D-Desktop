# 045 — `ecs-L6a`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : la base des systèmes : SystemDecl, SystemNeed, AccessList, conflicts, SystemSetup (avec ra

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/051-lots-ordre-de-lancement.md`

- **Vague** : V12
- **Lots (≤ 5)** : `ecs-L6a` (en cours), la reprise de `core-LT5`, `levee-base`, `levee-math`, `levee-ecs-a`
- **Ce qui la débloque** : `ecs-L5`, `core-LT4`, `reglages-L4a` ; rien pour la reprise ; la reprise pour `levee-base`, `levee-math`, `levee-ecs-a`
- **Remarque** : refaite le 2026-11-26 (DEC-236, DEC-237) ; fusionnés à cette date : `ordonnanceur-L5`, `reglages-L4b`, `commandes-L11`, `core-LT4`. La reprise donne aux autres le contrôle juste ; `levee-base` débloque sept lots (les unités) ; `levee-ecs-a` doit finir avant `ecs-L6c`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
