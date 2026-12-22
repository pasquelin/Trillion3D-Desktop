# 097 — `frame-systemes`

- **Famille** : P1
- **État** : FAIT (fusionné le 2026-12-21)
- **Ce que c'est** : point 1 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A40 : la table des systèmes d'une piste (StepSystems) et les

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-systemes` (créé par le conducteur le 2026-12-09, demandes de l'amendement 44 d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `002-boucle-d-image/014-decoupage-en-lots.md` A40.5)
- **Contenu** : point 1 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A40 : la table des systèmes d'une piste (`StepSystems`) et les commandes `system.*` qui la lisent et l'écrivent ; page du manuel `docs/help/en/world/systems.md` ; les lots de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A40 partent dans cet ordre, jamais deux en même temps (ils partagent `FrameStatus`, `src/commands/declared.rs`, `src/commands/board.rs`, `src/conductor/cycle.rs` et `src/service/nodes.rs`)
- **Fichiers possédés** : `crates/t3dd_frame/src/commands/systems.rs` (neuf), `crates/t3dd_frame/src/commands/mod.rs`, `crates/t3dd_frame/src/commands/declared.rs`, `crates/t3dd_frame/src/step/mod.rs` (les codes), `crates/t3dd_frame/src/step/resources.rs`, `crates/t3dd_frame/src/step/template.rs`, `crates/t3dd_frame/src/conductor/cycle.rs` (`install_step`), `crates/t3dd_frame/tests/systems.rs` (neuf)
- **Dépend de** : `tasks-interrupteur-systemes` (`ordonnanceur.md` amendement [`050-un-systeme-s-eteint-et-se-rallume-ses-executions-ses-sauts`](../005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md)), `ecs-L8b` (premier temps seul, `004-monde-entites-et-composants` 76.1, validé : la vue de `GraphSystems` et la marque de paire) ; et, vérifiées par `git diff --name-only develop...<branche>` le 2026-12-09 : `ecs-L7c` (`src/step/template.rs`), `doublons-10a` (`src/step/resources.rs`), `frame-suite-publication` (`src/commands/declared.rs`, `src/commands/mod.rs`, `src/conductor/cycle.rs`), `doublons-9-en-jeu` et `doublons-9-fiabilite` (`src/conductor/cycle.rs`)
- **Critère de fin** : —
- **Tests et bancs portés** : `system_list_reads_the_graphs_of_its_track` ; `a_system_switched_off_plans_nothing_from_the_next_step` ; `a_switch_survives_a_new_graph` ; `a_system_switched_on_sees_what_changed_while_off` ; `switching_a_predicted_system_in_a_running_pair_is_refused` ; `switching_allocates_nothing` ; `enable_and_disable_are_twins` ; **pas lancé**

## Rapport

Lot `frame-systemes`, fusionné le 2026-12-21.

- **Fait** : `system.list`, `system.describe`, `system.enable` et `system.disable` lisent et basculent les systèmes d'une piste. Un nouveau graphe garde les bascules.
- **Relecture complète et conformité** : 2 tours, trois défauts corrigés (graphe refusé, place vidée, réponse d'une bascule faite). Un système éteint tenait encore sa piste éveillée : corrigé ensuite (issue #86, `003-graphe-d-un-pas.md` A40.1).
- **Contrôle complet des lots réunis du 2026-12-21 (nuit)** : toutes les étapes passent ; quatre essais ou listes corrigés à la réunion, puis relancés.
