# 144 — `levee-math`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_math : 36 constantes Fixed ; les constantes de dimension pour les longueurs de tablea

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `levee-math`
- **Contenu** : `t3dd_math` : 36 constantes `Fixed` ; les constantes de dimension pour les longueurs de tableaux (66 refus), `HALF` ; 183 refus de structure (`core.md` amendement [`023-l-audit-tout-est-reglable-du-socle-et-du-projet`](../001-socle-du-moteur-et-reglages/amendements/023-l-audit-tout-est-reglable-du-socle-et-du-projet.md) point 10). Taille estimée : 450 lignes. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main
- **Fichiers possédés** : `crates/t3dd_math/**`
- **Dépend de** : reprise de `core-LT5`
- **Critère de fin** : idem
- **Tests et bancs portés** : tests de la crate, dont les valeurs figées sous `deterministic`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
