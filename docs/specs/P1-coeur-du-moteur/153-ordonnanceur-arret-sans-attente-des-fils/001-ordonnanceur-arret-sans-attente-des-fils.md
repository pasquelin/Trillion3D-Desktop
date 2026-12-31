# 153 — `tasks-arret`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_tasks : l'arrêt n'attend plus les workers de service endormis (005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md amende

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `tasks-arret`
- **Contenu** : `t3dd_tasks` : l'arrêt n'attend plus les workers de service endormis (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `026-l-audit-tout-est-reglable-du-code-fusionne` (archive) point 17) : `Scheduler::stop` attend la fin des pas en cours et la sortie des workers de frame, `StopReport::workers_left` compte les autres ; les tests de la sonde reprennent la classe par défaut du service. Taille estimée : 150 lignes. Aucun nombre en dur ; **précisé à l'arrêt de l'auteur** (2026-11-27) : un worker de service au repos (endormi, pas entré, ou réveillé et pas encore au travail) n'est pas attendu, par une seule marque « au repos » ; **premier tour de relecture complète** (2026-11-27, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `026-l-audit-tout-est-reglable-du-code-fusionne` (archive) point 17 (d) à (f)) : servir la sonde ou prendre part à une mesure est un travail ; le réveil du fil qui arrête seulement pendant un arrêt ; le lot lève aussi les cinq constantes sans phrase de `participant/mod.rs` et `participant/throttle.rs` (la règle resserrée du contrôle)
- **Fichiers possédés** : `crates/t3dd_tasks/src/participant/**`, `crates/t3dd_tasks/tests/**` ; **après sa conformité finale** (2026-11-27) : dans `crates/t3dd_tasks/tests/l4_jobs.rs`, la seule ligne `mod poll;` (ligne 11 : `tests/l4_common` appelle l'attente commune des tests) ; le reste de ce fichier est à `commandes-reveil` (son test, à partir de la ligne 88) : aucun recouvrement
- **Dépend de** : `levee-tasks`
- **Critère de fin** : idem
- **Tests et bancs portés** : `stop_never_waits_for_workers_of_service_kept_off_the_cores` ; les tests de la sonde sans classe forcée ; `stop_never_waits_for_a_worker_of_service_woken_and_kept_off_the_cores` (point 17 précisé) ; le modèle `loom` `a_worker_back_from_rest_never_runs_past_a_stop_that_left_it` (conformité courte) ; `a_worker_left_by_the_stop_never_serves_the_probe` ; les modèles `loom` du réveil du fil qui arrête et des deux allers-retours (premier tour de relecture)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
