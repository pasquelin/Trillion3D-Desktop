# 035 — `ordonnanceur-L2`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : noyau d'exécution ; lib.rs, fichiers vides de L3 à L5 ; seconde passe : vol « domaine d'ab

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/031-lots-ordonnanceur-md-14.md`

- `ordonnanceur-L2`
- noyau d'exécution ; `lib.rs`, fichiers vides de L3 à L5 ; **seconde passe** : vol « domaine d'abord », `PerfHintSink`, fin de nœud, `DedicatedRole::Peripheral`, `AttachedThread::set_timer_slack` ; **troisième passe** : `ThreadProvider` (`NativeThreads`, `NoThreads`), zéro fil de travail, appelant qui ne peut pas attendre, bande de fond `Deferred` pour `JobPriority::Background` ; `zero_worker_threads_run_everything_on_caller`, `caller_that_may_not_block_never_waits`
- `crates/t3dd_tasks/src/lib.rs`, `queue/**`, `participant/**`, `sleep.rs`, `threads.rs`, `fixed.rs`, `local.rs`, `counters.rs`, `tests/l2_*.rs`
- `ordonnanceur-L1` ; `core-L3`, `L4`, `L5` (DEC-223 : les remesures de `prep-ordonnanceur` B et C ne bloquent plus le lot ; TM-5 à TM-7, TM-10)
- 8 voleurs ; aucun réveil perdu ; 0 allocation ; `domain_first_steals_local_then_remote`, `perf_hint_*` (deux), `peripheral_thread_declared_and_listed`
- `tests/l2_*.rs` ; **mesures de `prep-ordonnanceur`** (commit mesuré `51bdf39`, versé en `6312072`) : la sonde sur un worker de frame qui va dormir, porte « en vol », fait absent quand la sonde est trop vieille, hystérésis, extinction, valeur atomique portée au registre par la façade ; `throttle_probe_never_runs_in_flight`, `stale_probe_makes_fact_absent`, `main_thread_class_reread_at_probe_rhythm`, `throttle_probe_off_costs_nothing`, `throttle_hysteresis_needs_consecutive_probes`
- ; mesure saturée du rapport entre niveaux sur les workers, après l'étalonnage de la rotation et jamais avec lui, remesurée seulement quand rien n'est en vol, coupée par un lot posé et retentée à l'intervalle suivant ; `level_calibration_after_spin_calibration_never_together`, `level_remeasure_waits_for_nothing_in_flight` ; **DEC-223** : le troisième indice de la sonde (`task.throttle.confined_probes`), coupé par défaut ; `confined_probes_off_by_default`, `confined_probes_flag_when_no_probe_comes_back_fast`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
