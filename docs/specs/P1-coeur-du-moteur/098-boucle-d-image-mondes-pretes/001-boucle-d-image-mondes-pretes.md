# 098 — `frame-mondes-pretes`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : points 2 et 3 de frame.md amendement 40 : les mondes prêtés d'un passage (ServiceLent impl

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-mondes-pretes` (créé par le conducteur le 2026-12-09, demandes de l'amendement 44 d'`ecs.md` ; `frame.md` amendement 40 point 5)
- **Contenu** : points 2 et 3 de `frame.md` amendement 40 : les mondes prêtés d'un passage (`ServiceLent` implémente `LentWorlds`, `commandes.md` amendement [`062-les-valeurs-d-un-type-nomme-a-l-execution-les-mondes-pretes`](../007-commandes-et-pilotage/amendements/062-les-valeurs-d-un-type-nomme-a-l-execution-les-mondes-pretes.md) point 4) et les événements de structure dits à la frontière (`World::tell_structure` à la fin du nœud 1) ; page du manuel `docs/help/en/frame/frame.md` ; après `frame-systemes`
- **Fichiers possédés** : `crates/t3dd_frame/src/conductor/lot.rs`, `crates/t3dd_frame/src/conductor/cycle.rs`, `crates/t3dd_frame/src/conductor/mod.rs`, `crates/t3dd_frame/src/service/nodes.rs`, `crates/t3dd_frame/src/step/boundary.rs`, `crates/t3dd_frame/src/commands/declared.rs` et `crates/t3dd_frame/src/commands/board.rs` (les champs de `frame.status`), `crates/t3dd_frame/tests/lent_worlds.rs` (neuf)
- **Dépend de** : `frame-systemes`, `commandes-pour-le-monde`, `ecs-L8b` (premier temps : `tell_structure`), `ecs-L8b-valeurs` (`entity.move`, `ecs.md` amendement 76, validé), `frame-suite-publication` (`src/conductor/lot.rs`, `cycle.rs`, `mod.rs`, `src/step/boundary.rs`, `src/commands/board.rs`)
- **Critère de fin** : —
- **Tests et bancs portés** : `a_move_lends_both_worlds_and_gives_them_back` ; `a_track_held_for_a_move_loses_at_most_its_bound` ; `a_track_not_home_is_lent_at_the_next_pass` ; `a_track_closed_while_held_is_let_go` ; `nothing_is_held_when_no_call_lends` ; `a_paired_running_track_is_not_lent` ; **pas lancé**

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
