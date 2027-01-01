# 098 — `frame-mondes-pretes`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : points 2 et 3 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A40 : les mondes prêtés d'un passage (ServiceLent impl

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-mondes-pretes` (créé par le conducteur le 2026-12-09, demandes de la précision 44 d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `002-boucle-d-image/014-decoupage-en-lots.md` A40.5)
- **Contenu** : points 2 et 3 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A40 : les mondes prêtés d'un passage (`ServiceLent` implémente `LentWorlds`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`007-commandes-les-trois-surfaces.md` §3.15](../007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md)) et les événements de structure dits à la frontière (`World::tell_structure` à la fin du nœud 1) ; page du manuel `docs/help/en/frame/frame.md` ; après `frame-systemes`
- **Fichiers possédés** : `crates/t3dd_frame/src/conductor/lot.rs`, `crates/t3dd_frame/src/conductor/cycle.rs`, `crates/t3dd_frame/src/conductor/mod.rs`, `crates/t3dd_frame/src/service/nodes.rs`, `crates/t3dd_frame/src/step/boundary.rs`, `crates/t3dd_frame/src/commands/declared.rs` et `crates/t3dd_frame/src/commands/board.rs` (les champs de `frame.status`), `crates/t3dd_frame/tests/lent_worlds.rs` (neuf)
- **Dépend de** : `frame-systemes`, `commandes-pour-le-monde`, `ecs-L8b` (premier temps : `tell_structure`), `ecs-L8b-valeurs` (`entity.move`, `004-monde-entites-et-composants` 76.1, validé), `frame-suite-publication` (`src/conductor/lot.rs`, `cycle.rs`, `mod.rs`, `src/step/boundary.rs`, `src/commands/board.rs`)
- **Critère de fin** : —
- **Tests et bancs portés** : `a_move_lends_both_worlds_and_gives_them_back` ; `a_track_held_for_a_move_loses_at_most_its_bound` ; `a_track_not_home_is_lent_at_the_next_pass` ; `a_track_closed_while_held_is_let_go` ; `nothing_is_held_when_no_call_lends` ; `a_paired_running_track_is_not_lent` ; **pas lancé**

## Précision (2026-12-21, vue à la relecture de `commandes-pour-le-monde`)

- **Le cas.** Un hôte accepte de prêter une piste et ne la prête jamais. Le déplacement attend alors sans fin. Il bloque les appels globaux derrière lui, et `engine.stop`.
- **Ce que ce lot fait.** L'arrêt du moteur n'attend jamais un prêt : il termine le déplacement en attente avec une erreur claire. Une piste qui ne sera pas prêtée finit l'attente avec une erreur, comme une piste fermée finit en `not_found`. L'attente ordinaire d'une piste qui rentre n'est jamais refusée : cette promesse reste.
- **Essais.** L'arrêt demandé pendant une attente se termine. Un déplacement en attente ne retient pas les appels globaux qui n'ont pas besoin de ses mondes, sans changer l'ordre du nœud S2 entre ceux qui en ont besoin.

## Rapport

**Fait.**

- `ServiceLent` implémente `LentWorlds` : `entity.move` s'exécute au nœud S2 sur les deux mondes, puis les mondes rentrent.
- Le conducteur tient une piste demandée, prête son lot au lot de service suivant, puis la rend (`conductor/cycle/lend.rs`).
- Le nœud 1 dit les événements de structure à la frontière. Le lot de service les dit en pause.
- `frame.status` dit `lend_wanted`, `lend_holds` et `lend_held_ns_max`.
- L'arrêt du moteur termine l'appel qui attend, avec une erreur. Il n'attend jamais un prêt.

**Choix.**

- L'ordre du nœud S2 reste entre les appels qui partagent un monde. Les autres appels passent devant celui qui attend.
- Un appel qui attend redemande tous ses mondes à chaque passe. Sinon deux appels qui partagent un monde peuvent s'attendre sans fin.
- Une piste en cours de retrait n'est jamais prêtée.

**Hors des fichiers possédés.** `t3dd_command` (`boundary.rs`, `registry.rs`, `context.rs`) pour l'attente et l'arrêt ; `conductor/cycle/lend.rs` (neuf) ; `service/mod.rs` ; un essai de `t3dd_ecs`.

**Essais.** `crates/t3dd_frame/tests/lent_worlds.rs`, `crates/t3dd_command/src/tests/lent.rs` et `the_room_of_the_worlds_lent_is_kept`. Aucun banc.

La relecture complète et la conformité se font avant la fusion.
