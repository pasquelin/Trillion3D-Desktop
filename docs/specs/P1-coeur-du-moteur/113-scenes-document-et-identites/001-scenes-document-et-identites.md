# 113 — `scene-L2`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : document, identités, index ; seconde passe : AssetRef, source_key ; troisième passe (deman

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `scene-L2`
- **Contenu** : document, identités, index ; seconde passe : `AssetRef`, `source_key` ; **troisième passe (demandes d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)** : `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder`
- **Fichiers possédés** : `src/document/**`, `src/identity/**`, `src/index/**`, `tests/identity.rs`
- **Dépend de** : `scene-L1` ; `ecs-L3`
- **Critère de fin** : « identités », « inconnues », trois aller-retour ; `asset_path_refused`, `asset_ref_round_trips`, `source_key_found`
- **Tests et bancs portés** : `tests/identity.rs`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
