# 100 — `frame-etalonnage-photo`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : l'appel de l'étalonnage de la photo du monde (t3dd_ecs::rollback, écrit par ecs-L10c) au m

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-etalonnage-photo` (`002-boucle-d-image/006-multijoueur-par-defaut.md` et `002-boucle-d-image/014-decoupage-en-lots.md` A62.2, brouillon, 2026-12-16)
- **Contenu** : l'appel de l'étalonnage de la photo du monde (`t3dd_ecs::rollback`, écrit par `ecs-L10c`) au même endroit que `t3dd_ecs::spatial::calibrate_propagation`, hors de l'image, sur les workers de frame, sous `#[cfg(feature = "rollback")]` ; le résultat posé sur chaque monde qui prédit
- **Fichiers possédés** : `crates/t3dd_frame/tests/photo_calibration.rs` (neuf) ; par exception, `crates/t3dd_frame/src/conductor/cycle.rs`
- **Dépend de** : `ecs-L10c` ; `frame-L9` ; `frame-systemes`, `frame-mondes-pretes` et `frame-regel`, qui touchent `cycle.rs` et passent avant lui ; **jamais en même temps qu'eux**
- **Critère de fin** : essai vert, la crate avec et sans l'option `rollback`
- **Tests et bancs portés** : `photo_calibration_runs_beside_propagation`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
