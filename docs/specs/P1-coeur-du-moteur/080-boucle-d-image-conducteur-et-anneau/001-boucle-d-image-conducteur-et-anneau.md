# 080 — `frame-L2`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : conducteur, anneau ; crochet de piste TrackHook (LotChoice::Run ou NotYet, redemandé à la 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-L2`
- **Contenu** : conducteur, anneau ; crochet de piste `TrackHook` (`LotChoice::Run` ou `NotYet`, redemandé à la fin de chaque lot de pas de l'autre piste ; `validate_graph` à chaque compilation), plus de deux graphes par piste (DEC-136, sans code d'option) ; **seconde passe (§3.16)** : cycle `lockstep`, source d'horloge extérieure et son repli, plusieurs étages de sortie, `PresentationClock`, `PacingMarkers`, précision de l'attente, `HelperSleepWaiter`, `FutexDeadlineWaiter`, `FrameLoad` ; **troisième passe** : mode conduit par l'hôte (`ConductorDrive::Host`, `run_one_image`), `host_driven_image_never_waits` ; **mesures de `prep-ordonnanceur`** (commit mesuré `51bdf39`, versé en `6312072`, machine de mesure seulement) : test `conductor_never_runs_the_probe` : la sonde ne tourne jamais chez le conducteur, son cycle reste sous 2 µs
- **Fichiers possédés** : `src/conductor/**`, `src/ring/**`, `src/pacing/**`, `src/clock_source/**` (coquilles de `frame-L0`), `tests/l2_*.rs` ; contre-relecture : l'emplacement du crochet de fin d'exécution `RunEndHook` (un par genre de lot, vide par défaut), appelé par le port sur le worker avant le dépôt ; tests `run_end_hook_called_on_worker_before_deposit` et `conductor_end_hook_costs_nothing` ; aucune dépendance ajoutée ; **`002-boucle-d-image/001-frame-sommaire-et-validation.md` A7** : boîtes aux lettres et listes de retour de réglages par piste et par étage (`SettingsMailbox`, `SettingsReturns`), route distribuée au retour du lot de service (`SettingsRoute`), `ServiceDue` dans l'heure de réveil, réveil d'une piste endormie et lot de zéro pas d'une piste en pause qui reçoivent un tampon, contre-pression `frame.settings.held_back`, `ImageInput::apply_settings()` au début de chaque image
- **Dépend de** : `frame-L1` ; `ordonnanceur-L3` ; `commandes-L1` (seconde passe : `TimeBase`) ; **ne dépend plus** des réponses de `prep-image-par-image` (DEC-223 : le cycle `lockstep` est codé sur sa forme écrite, le banc le vérifie après, TM-R3)
- **Critère de fin** : `tracks_run_concurrently`, `output_stall_bounded`, `refused_run_is_retried`, C-2 ; `hooks_cost_nothing_when_empty`, `track_hook_not_yet_is_reasked` ; `external_clock_drives_steps`, `clock_source_loss_falls_back_visibly`, `two_output_stages_keep_their_rates`, `waiter_precision_is_reported`, `helper_sleep_waiter_wakes_early_and_on_time`, `frame_load_reports_gpu_when_given` (`timecode_source_is_a_time_base` va à `frame-L6`)
- **Tests et bancs portés** : `tests/l2_*.rs` ; `002-boucle-d-image/001-frame-sommaire-et-validation.md` A7 : `settings_mailbox_moves_allocate_nothing`, `service_due_wakes_the_conductor_once`, `paused_track_takes_its_settings`, `full_mailbox_holds_back_the_main_service`, `output_settings_apply_at_image_start`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
