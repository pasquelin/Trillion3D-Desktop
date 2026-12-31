# 079 — `frame-L1`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : temps et pistes ; TrackRole dans TrackSpec, TrackGroup (DEC-136) ; seconde passe : Rate da

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-L1`
- **Contenu** : temps et pistes ; `TrackRole` dans `TrackSpec`, `TrackGroup` (DEC-136) ; **seconde passe** : `Rate` dans `TrackSpec` et l'ancre, modes `lockstep` et `external` ; **DEC-223** : `tick_at`, le pas qui contient un instant, par l'inverse corrigé `Rate::index_at_ns` de `core-L1` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.3)
- **Fichiers possédés** : `src/clock/**`, `src/track/**`, `tests/l1_*.rs`
- **Dépend de** : `frame-L0` ; `reglages-L1`
- **Critère de fin** : `catchup_follows_rate`, `segment_index_never_grows`, `time_scale_does_not_change_results`, `tracks_grow_without_restart`… ; `rational_rate_never_drifts`
- **Tests et bancs portés** : `tests/l1_*.rs`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
