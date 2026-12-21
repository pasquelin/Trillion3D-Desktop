# 072 — `tasks-interrupteur-systemes`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : vérifiées par git diff --name-only develop...<branche> le 2026-12-09 : doublons-9-en-jeu e

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `tasks-interrupteur-systemes` (créé par le conducteur le 2026-12-09, demandes de l'amendement 44 d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `ordonnanceur.md` amendement [`050-un-systeme-s-eteint-et-se-rallume-ses-executions-ses-sauts`](../005-ordonnanceur-de-taches/amendements/050-un-systeme-s-eteint-et-se-rallume-ses-executions-ses-sauts.md) point 6)
- **Contenu** : `ordonnanceur.md` amendement [`050-un-systeme-s-eteint-et-se-rallume-ses-executions-ses-sauts`](../005-ordonnanceur-de-taches/amendements/050-un-systeme-s-eteint-et-se-rallume-ses-executions-ses-sauts.md) : un mot d'arrêt par nœud (`held`), `Scheduler::switch_system`, les comptes d'exécutions, de sauts et de temps sans rien payer pour un saut ; page du manuel `docs/help/en/scheduler/scheduler.md` ; il ouvre `frame-systemes`
- **Fichiers possédés** : `crates/t3dd_tasks/src/graph/body.rs`, `crates/t3dd_tasks/src/graph/run.rs`, `crates/t3dd_tasks/src/graph/api.rs`, `crates/t3dd_tasks/src/graph/error.rs`, `crates/t3dd_tasks/src/diagnostics.rs` (le rapport de `task.graph.get`), `crates/t3dd_tasks/src/commands/declared.rs` (les champs du résultat), `crates/t3dd_tasks/tests/switch.rs` (neuf)
- **Dépend de** : vérifiées par `git diff --name-only develop...<branche>` le 2026-12-09 : `doublons-9-en-jeu` et `tasks-voies-panique` (`crates/t3dd_tasks/src/diagnostics.rs`)
- **Critère de fin** : —
- **Tests et bancs portés** : `a_switched_off_node_plans_nothing_and_counts_a_skip` ; `resume_keeps_a_switch_off` et `a_switch_on_keeps_a_suspension` ; `a_switch_of_a_template_node_is_refused` ; `runs_and_skips_sum_to_the_steps` ; `skips_never_read_below_zero` ; `a_skipped_node_writes_nothing` ; `node_counters_allocate_nothing` ; `bench/ordonnanceur` rejoué avant et après le lot, l'écart dans le bruit (DEC-130) ; **FUSIONNÉ** le 2026-12-11 (`6a805f291`) : trois tours de relecture complète, conformité versée, contrôle complet passé ; `ordonnanceur.md` amendement [`060-l-interrupteur-des-systemes-tel-que-le-lot-l-ecrit`](../005-ordonnanceur-de-taches/amendements/060-l-interrupteur-des-systemes-tel-que-le-lot-l-ecrit.md) validé (DEC-233) ; fichiers hors de la ligne, justifiés à son point 5 : `graph/compile.rs`, `graph/spec.rs`, `tests/l3_graph.rs`, `tests/l5_commands.rs` ; voisin : `lot/doublons-16-essais` (mêmes fichiers, le second fusionné repasse le contrôle complet) ; **reste ouvert** : `bench/ordonnanceur` avant et après, au calme

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
