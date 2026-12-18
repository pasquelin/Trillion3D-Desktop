# 113 — `scene-L2`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : document, identités, index ; seconde passe : AssetRef, source_key ; troisième passe (deman

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/041-lots-reglages-md-14.md`

- **Id** : `scene-L2`
- **Contenu** : document, identités, index ; seconde passe : `AssetRef`, `source_key` ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder`
- **Fichiers possédés** : `src/document/**`, `src/identity/**`, `src/index/**`, `tests/identity.rs`
- **Dépend de** : `scene-L1` ; `ecs-L3`
- **Critère de fin** : « identités », « inconnues », trois aller-retour ; `asset_path_refused`, `asset_ref_round_trips`, `source_key_found`
- **Tests et bancs portés** : `tests/identity.rs`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
