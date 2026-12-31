# 037 — `ordonnanceur-L4`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : voies, minuteurs, JobRunner ; seconde passe : tolérance et regroupement des minuteurs, mar

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ordonnanceur-L4`
- **Contenu** : voies, minuteurs, `JobRunner` ; seconde passe : tolérance et regroupement des minuteurs, marge de minuterie sous Linux, fond qui cède à l'énergie ; **l'ancien texte `021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2` (archive)** : `JobRunner` par un `Weak` du registre, places fixes des travaux, jetons hors de la réserve, `SteppedJob` et `JobSpawner`, étagère des pas prise par les deux familles, liste des reprises, `set_energy_state` (seuls les travaux `Background` cèdent), voie reprise à la fermeture de son exécution, `wake_service_at` par la table des minuteurs
- **Fichiers possédés** : `src/lane.rs`, `src/timer.rs`, `src/job.rs`, `tests/l4_*.rs` ; **exception écrite (l'ancien texte `021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2` (archive) point 1)**, pour les points d'accroche seulement : `src/participant/{mod,config,scheduler,worker,context,take,post,error}.rs`, `src/queue/task_ref.rs`, `src/fixed.rs`, `src/graph/run.rs`, `src/wake_model.rs`, `src/lib.rs`, `tests/l2_threads.rs` (commentaires et attentes du point 7), la ligne `t3dd_command` de `crates/t3dd_tasks/Cargo.toml` (DEC-234) ; **exceptions des anciens textes `022-l-ecriture-de-l4` à `024-la-relecture-de-l4-zone-b-voies-minuteurs-gardien-du-temps` (archive)** : `src/participant/sleep.rs`, `worker.rs`, `attached.rs`, `src/atomics.rs`, `src/graph/model.rs`, `src/graph/table.rs`, `src/queue/mod.rs`, `src/counters.rs`, `src/threads.rs`, `tests/l2_core.rs`, `tests/l2_probe.rs`, `tests/l2_threads.rs` (l'ancien texte `024-la-relecture-de-l4-zone-b-voies-minuteurs-gardien-du-temps` (archive) point 13)
- **Dépend de** : `ordonnanceur-L2`, `L3` ; `commandes-L1` (pas `commandes-L11`)
- **Critère de fin** : voies, minuteurs, travaux annulés ; `timers_coalesce_within_tolerance`, `background_yields_when_hot` ; troisième passe : `blocking_write_never_runs_on_a_frame_worker` ; l'ancien texte `021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2` (archive) : `command_job_never_on_frame_worker`, `stepped_job_taken_by_service_while_a_run_is_open`, `lane_resumes_when_its_run_closes`, `lane_never_overtakes_a_stopped_head`, `overflowed_token_comes_back`, `job_steps_allocate_nothing`, `registry_gone_drops_its_jobs`, `normal_job_keeps_running_when_hot`, `timer_never_fires_before_due_nor_after_window`, `wake_service_at_goes_through_the_table` ; modèles loom du point 17
- **Tests et bancs portés** : `tests/l4_*.rs`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
