# 191 — `frame-service-par-piste`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : une poignée par laquelle un travail hors d'un lot (le gardien de l'arrêt, un travail de fo

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-service-par-piste` (neuf, 2026-11-30)
- **Contenu** : une poignée par laquelle un travail hors d'un lot (le gardien de l'arrêt, un travail de fond) demande un lot de service à une piste nommée et réveille le conducteur, sans verrou : `TrackServiceHandle::request`, `FrameConductor::track_service`, `ServiceContext::track_service`, la raison `ServiceDemand::MODULE_WORK` ; une piste en pause joue un lot sans pas, une piste endormie est servie sans reprendre sa simulation ; rien au repos
- **Fichiers possédés** : `crates/t3dd_frame/src/conductor/service_request.rs` (neuf) ; les seules lignes que `002-boucle-d-image/014-decoupage-en-lots.md` A25.4 nomme dans `src/conductor/cycle.rs`, `src/conductor/mod.rs`, `src/lib.rs`, `src/service/swap.rs`, `src/commands/mod.rs` et dans ce qui construit un `ServiceContext` ; `tests/l2_cases/service_request.rs` (neuf)
- **Dépend de** : aucun lot ouvert sur ces fichiers : `frame-L6a`, `frame-L6b`, `frame-calage-images`, `frame-sortie-au-repos` et `frame-attente-precise` les touchent aussi, jamais ouverts ensemble ; ordre fixé le 2026-11-30 : `frame-L6a` et `frame-L6b`, déjà commencés, d'abord ; entre lui et `frame-sortie-au-repos`, celui qui est prêt le premier part, et à égalité `frame-sortie-au-repos` (DEC-258)
- **Critère de fin** : `tools/check.sh` ; zéro allocation dans `request` et dans la lecture du conducteur (`track_service_path_allocates_nothing`)
- **Tests et bancs portés** : `track_service_request_runs_a_paused_track_lot`, `track_service_request_serves_a_sleeping_track`, `track_service_request_wakes_a_resting_conductor`, `track_service_request_lost_never` (chaque ordre forcé entre la demande, la lecture du résumé et la mise au repos), `track_service_for_a_retired_track_is_counted`, `no_track_service_request_costs_one_load_per_cycle` ; `002-boucle-d-image/001-frame-sommaire-et-validation.md` A25 (validé par DEC-233) ; **en dépendent** : `arret-garde-travail` et `scene-L7` ; **reçoit en plus** (remise de `002-boucle-d-image/004-point-de-service-et-publication.md` A38.14 (a), décision du conducteur du 2026-12-08 : remis, pas retiré) : en pause, un dû né juste avant la pause se paie par un lot sans pas — le nœud 1 sans pas, le nœud 9 qui publie depuis le dû, le nœud 10 qui l'écrit dans un emplacement ; essai `a_debt_born_before_a_pause_is_paid_by_a_lot_without_a_step`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
