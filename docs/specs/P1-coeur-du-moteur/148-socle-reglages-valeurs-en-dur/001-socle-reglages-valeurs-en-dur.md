# 148 — `levee-settings`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_settings, t3dd_settings_macros : E1 (dérivation des trois ensembles : 32 réglages et 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `levee-settings`
- **Contenu** : `t3dd_settings`, `t3dd_settings_macros` : E1 (dérivation des trois ensembles : 32 réglages et 18 rangs), E2 à E8, E10, E11 (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` points 17 à 29) ; les constantes associées et les textes des expressions (point 15) ; deux réglages neufs ; la table des machines synthétiques en données (97 refus) ; 36 constantes. Taille estimée : 1 300 lignes, dont environ 600 retirées. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main ; **point 55 (c) à (f)** (conformité finale) ; le contrôle d'avance d'une écriture directe, qui existait avant le lot, part à `reglages-ecriture-directe`
- **Fichiers possédés** : `crates/t3dd_settings/**`, `crates/t3dd_settings_macros/**` (dont `tests/commands_coverage.rs`, en-tête compris) ; fichier neuf `crates/t3dd_settings/data/synthetic_machines.facts` ; `docs/help/en/settings/settings.md` (les paragraphes des refus et des valeurs imposées, points 50 (b) à 54)
- **Dépend de** : `levee-base`
- **Critère de fin** : idem
- **Tests et bancs portés** : tests des deux crates ; `resolves_on_synthetic_machines` sur la table en données

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
