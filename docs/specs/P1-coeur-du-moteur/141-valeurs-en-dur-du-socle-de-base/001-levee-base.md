# 141 — `levee-base`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_base : 104 constantes Fixed ; 70 refus de structure ; les unités communes publiques (

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/051-lots-ordre-de-lancement.md`

- **Lot** : `levee-base` (DEC-236)
- **Lots qui en dépendent, directement ou non** : à recalculer
- **Directement** : 8 (`levee-alloc`, `levee-journal-collections-profiling`, `levee-settings`, `levee-command`, `levee-mcp-utcp`, `levee-tasks`, `levee-frame`, `core-L7a`)
- **Pourquoi il compte** : les unités communes ; il ouvre la chaîne `levee-settings` → `levee-frame` → `frame-L3`, sur le chemin critique

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
