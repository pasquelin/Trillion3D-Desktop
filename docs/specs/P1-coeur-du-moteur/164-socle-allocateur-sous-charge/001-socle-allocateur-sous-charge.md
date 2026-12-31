# 164 — `alloc-sous-charge`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un ouvrier fait ce qu'il garde avant de poser sa classe, et le démarrage l'attend : épingl

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `alloc-sous-charge` (créé par le conducteur le 2026-12-09, après deux allocations sans trace d'`alloc_frame` sous charge ; `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `053-un-ouvrier-fait-ce-qu-il-garde-avant-de-poser-sa-classe` (archive))
- **Contenu** : **un ouvrier fait ce qu'il garde avant de poser sa classe, et le démarrage l'attend** : épinglage, arène et cache à la classe de naissance, puis la classe ; le démarrage attend les ouvriers de service au plus `task.service.start_wait_ms` (défaut mesuré : 100 ms) et le dit une fois au journal au-delà ; un ouvrier né sous sa classe la relève d'abord ; `task.worker.list` dit `provisioned` (deux décisions du mainteneur par questionnaire du 2026-12-09 : le nouvel ordre, l'attente bornée)
- **Fichiers possédés** : `crates/t3dd_tasks/src/participant/{worker,scheduler,mod,config,check}.rs`, `commands/settings.rs`, `diagnostics.rs`, `tests/l2_probe.rs`, `tests/l5_commands.rs`, `docs/help/en/scheduler/scheduler.md`
- **Dépend de** : —
- **Critère de fin** : ses tests ; `tools/check.sh`
- **Tests et bancs portés** : `a_worker_makes_what_it_keeps_before_it_poses_its_class`, `the_start_returns_with_every_worker_of_service_provisioned`, `the_start_goes_on_past_its_bound_and_says_so`, `a_worker_born_under_its_class_raises_it_first`, `a_start_waits_for_workers_of_service_kept_off_the_cores_its_bound_at_most` ; **fusionné le 2026-12-10** : trois tours de relecture complète, conformité finale et ses retouches, l'ancien texte `053-un-ouvrier-fait-ce-qu-il-garde-avant-de-poser-sa-classe` (archive) validé par le conducteur ; `tools/check.sh` passé sauf `alloc_frame` une fois sous une charge de 150 (758 octets, autre source)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
