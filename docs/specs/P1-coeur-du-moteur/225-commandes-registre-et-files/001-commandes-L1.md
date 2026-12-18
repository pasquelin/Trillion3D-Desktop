# 225 — `commandes-L1`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_command : registre, porte, frontière, files, travaux, événements, relevé, scripts, re

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/051-lots-ordre-de-lancement.md`

- **Lot** : `commandes-L1`
- **Lots qui en dépendent, directement ou non** : 46
- **Directement** : **22**, le plus grand nombre (seconde passe : `frame-L2` l'attend aussi, pour `TimeBase`, et `scene-L10` ; troisième passe : `reglages-L3`, pour `StorageBackend` ; DEC-223 : `commandes-L10`)
- **Pourquoi il compte** : registre, frontière, historique, `BackgroundRunner`, et depuis DEC-136 les commandes de jeu (attendues aussi par `ecs-L5`, `frame-L3`, `frame-L9`, `core-LT7`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
