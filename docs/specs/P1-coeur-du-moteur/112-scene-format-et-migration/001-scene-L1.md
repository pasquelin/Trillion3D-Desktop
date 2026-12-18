# 112 — `scene-L1`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : format et migration ; seconde passe : écrivain TOML 1.0, ligne #:schema, clés réservées, p

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/041-lots-reglages-md-14.md`

- **Id** : `scene-L1`
- **Contenu** : format et migration ; **seconde passe** : écrivain TOML 1.0, ligne `#:schema`, clés réservées, pistes, `meta`, `source_key`, chargement différé, fichiers d'or ; **DEC-223** : la courbe d'une piste écrite en sous-table `[object.track.curve]` (TOML 1.0), pentes d'hermite et poignées de bézier définies (§3.20) ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `cell_delta_round_trips`, `cell_delta_base_mismatch_kept`, `sound_track_event_curve_round_trips`, `effect_instance_round_trips_seed`, `thumbnail_key_round_trips`, `save_golden_files_open_current`, `save_newer_than_game_refused`
- **Fichiers possédés** : `src/format/**`, `src/migrate/**`, `tests/format.rs`, `tests/migrate.rs`
- **Dépend de** : `scene-L0` ; `ecs-L1`, `L2` ; `prep-scene-formats` (mesuré) ; **ne dépend plus** de `prep-pistes` (DEC-223 : le format des pistes est écrit au §3.20 de `scene.md`, L1 le code ; un défaut d'aller-retour que le banc trouverait se corrige ensuite, point P1 du §13)
- **Critère de fin** : « format », « migration » ; `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output`, `golden_files_open_current`, `reserved_keys_round_trip_bytes`, `unknown_curve_kind_kept` ; DEC-223 : `track_curve_written_as_subtable`, `track_curve_inline_read`, `track_keys_round_trip_bits`
- **Tests et bancs portés** : ces fichiers

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
