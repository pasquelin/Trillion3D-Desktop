# 046 — `ecs-L6b`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : les attributs : DEC-136 : predicted des composants, ressources et systèmes et leurs refus 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/051-lots-ordre-de-lancement.md`

- **Vague** : V13
- **Lots (≤ 5)** : `ecs-L6b` (dès `ecs-L6a` fusionné), `levee-settings`, `levee-alloc`, `levee-command`, `levee-mcp-utcp`
- **Ce qui la débloque** : `ecs-L6a`, `levee-base`
- **Remarque** : `ecs-L6b` en tête : chemin critique ; `levee-settings` ouvre `levee-frame` ; `levee-mcp-utcp` ouvre la chaîne de `core-L7a` (par `commandes-L4d`) ; `levee-reflect` attend une place

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
