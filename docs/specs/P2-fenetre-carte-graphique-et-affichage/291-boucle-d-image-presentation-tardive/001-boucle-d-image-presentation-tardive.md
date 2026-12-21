# 291 — `frame-presentation-tardive`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : pas lancé : attend frame-accroche-entrees, qui crée InputSinceBoundary dans t3dd_frame ; s

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `frame-presentation-tardive`
- **Design** : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §4 (`LatePresentation`), `002-boucle-d-image/004-point-de-service-et-publication.md` A13.95 (f)
- **Fichiers accordés en plus de la ligne du design** : `crates/t3dd_frame/src/publish/**` (le trait et son export), son test ; **`002-boucle-d-image/005-scene-immobile-et-latence.md` A14.118** : déclare `frame.late.blend_span_ms` et `frame.late.blend_ticks` (portée `track`, défauts, bornes et sources du §9 de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), qu'il lit, avec la règle commune de conversion d'une durée en pas de `t3dd_frame::settings` ; essai `late_blend_follows_track_rate` ; `crates/t3dd_frame/src/settings/history.rs` (la déclaration de `frame.late.*` et son entrée dans `SETTING_SETS`) (`002-boucle-d-image/001-frame-sommaire-et-validation.md` A17)
- **État** : **pas lancé** : attend `frame-accroche-entrees`, qui crée `InputSinceBoundary` dans `t3dd_frame` ; sorti de `frame-L4` le 2026-11-28 ; attend aussi `frame-L6a` (`ticks_at`, `SETTING_SETS`) ; prend `src/settings/history.rs` avant `frame-L6b` ; si `frame-L6b` est déjà ouvert, attend la fusion de son premier temps (`002-boucle-d-image/014-decoupage-en-lots.md` A19.180)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
