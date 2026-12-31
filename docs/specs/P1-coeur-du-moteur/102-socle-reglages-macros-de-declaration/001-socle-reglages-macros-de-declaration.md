# 102 — `reglages-L2`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_settings_macros, crate créée entière (simulation exige scope = track, DEC-136) ; sa s

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `reglages-L2`
- **Contenu** : `t3dd_settings_macros`, crate créée entière (`simulation` exige `scope = track`, DEC-136) ; sa seule ligne au manifeste de `t3dd_settings` et la réexportation de `lib.rs` ; seconde passe : `only_in`, refus d'un `debug.*` marqué `simulation` ; **troisième passe (demandes d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)** : `editor_settings_refuse_project_source` ; **DEC-226** : sa ligne de `tools/crates.tsv` et la carte régénérée, dans le commit qui crée la crate
- **Fichiers possédés** : `crates/t3dd_settings_macros/**` ; la ligne `t3dd_settings_macros` de `tools/crates.tsv` ; `docs/regles/16-decoupage-en-crates.md` (régénéré) ; par exception écrite (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §14, ligne L1), la ligne `t3dd_settings_macros` de `crates/t3dd_settings/Cargo.toml` et la ligne de réexportation de `crates/t3dd_settings/src/lib.rs`
- **Dépend de** : `reglages-L1` (interface publiée) ; `ecs-L2` ; `core-L0` ; `core-L0b`
- **Critère de fin** : compilation réussie et refusée ; `default_exists_once`
- **Tests et bancs portés** : tests de la crate

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
