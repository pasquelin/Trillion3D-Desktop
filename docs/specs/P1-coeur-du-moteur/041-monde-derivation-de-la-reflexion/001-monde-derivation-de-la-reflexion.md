# 041 — `ecs-L2`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : #[derive(Reflect)] ; seconde passe : attributs color_space, display ; troisième passe (dem

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ecs-L2`
- **Contenu** : `#[derive(Reflect)]` ; seconde passe : attributs `color_space`, `display` ; **troisième passe (demandes d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)** : `editor_attributes_in_descriptor`, `exported_catalog_round_trips`, `exported_catalog_ignores_keys`
- **Fichiers possédés** : `crates/t3dd_reflect_macros/**`
- **Dépend de** : `ecs-L1` ; `core-L0b`
- **Critère de fin** : compilation réussie et refusée ; `derived_desc_equals_handwritten` ; `timecode_field_without_format_refused` (seconde passe)
- **Tests et bancs portés** : tests de la crate

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
