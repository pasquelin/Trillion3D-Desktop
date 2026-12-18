# 227 — `commandes-L3`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_link, ses réglages link. ; Windows : la prise de domaine Unix, la boucle locale TCP e

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/051-lots-ordre-de-lancement.md`

- **Vague** : V17
- **Lots (≤ 5)** : `commandes-L3`, `scene-L5`, `scene-L6`, `frame-L6`, `levee-project`
- **Ce qui la débloque** : `core-L6`, `scene-L4`, `frame-L5`, `levee-frame`
- **Remarque** : **à la fin de la vague, les treize lots `levee-*` sont fusionnés : l'agent qui conduit fusionne `core-LT5`**, étape `hardcoded` bloquante (DEC-236) ; dès lors, chaque lot lance `dev.hardcoded.check` sur ses fichiers

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
