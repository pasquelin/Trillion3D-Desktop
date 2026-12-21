# 099 — `frame-regel`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : point 4 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A40 (`004-monde-entites-et-composants` 44.1 (b)) : world.types.reload 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-regel` (créé par le conducteur le 2026-12-09, demandes de l'amendement 44 d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `002-boucle-d-image/014-decoupage-en-lots.md` A40.5)
- **Contenu** : point 4 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A40 (`004-monde-entites-et-composants` 44.1 (b)) : `world.types.reload` dans un hôte qui tourne, le regel hors liaison, fait au service ; et les trois charges que lui reporte `004-monde-entites-et-composants` 79.1 (point 4, point 1) : **lever `ecs.binding_open`** (le refus de `world.types.reload` sur un monde lié et de son essai à blanc ; essai `types_reload_with_a_binding_waits_for_its_service`, qui attend alors le service au lieu du refus), **remettre la mise en file** (`World::ask_rekey`, `WorldCells::types_waiting`, `World::types_reloaded`, `scheduled: true` dans `TypesReloadResult` ; essai `types_reload_in_a_running_host_rekeys_at_the_service`), **rappeler `name_relation_keys` après `apply_rekey`**, par une entrée interne de `t3dd_ecs` ou par l'ouverture qu'il faudra, pour qu'un type de lien ajouté par un regel prenne la règle réglée (essai `a_link_type_added_by_a_reload_takes_its_set_rule`) ; page du manuel `docs/help/en/frame/frame.md`, après `frame-mondes-pretes`
- **Fichiers possédés** : `crates/t3dd_frame/src/conductor/cycle.rs`, `crates/t3dd_frame/src/conductor/lot.rs`, `crates/t3dd_frame/src/conductor/service.rs`, `crates/t3dd_frame/src/service/birth.rs`, `crates/t3dd_frame/src/service/nodes.rs` (S6), `crates/t3dd_frame/src/service/mod.rs`, `crates/t3dd_frame/src/service/rekey.rs` (neuf), `crates/t3dd_frame/src/commands/declared.rs` et `crates/t3dd_frame/src/commands/board.rs`, `crates/t3dd_frame/tests/rekey.rs` (neuf) ; par exception, `crates/t3dd_engine/src/run/source.rs`
- **Dépend de** : `frame-mondes-pretes`, `ecs-L8b` (premier temps seul, `004-monde-entites-et-composants` 76.1, validé : `prepare_rekey`, `apply_rekey`, la demande et l'issue dans le monde), `facade-pour-le-monde` (les déclarations publiées) ; `doublons-9-en-jeu`, `doublons-9-fiabilite` et `doublons-10a` (`crates/t3dd_engine/src/run/source.rs`)
- **Critère de fin** : —
- **Tests et bancs portés** : `types_reload_in_a_running_host_rekeys_at_the_service` ; `a_refused_reload_keeps_the_graphs_and_the_world_and_is_said` ; `the_rekey_pause_is_one_lot_of_rekey` ; `types_reload_is_refused_in_a_running_pair` ; `a_link_type_added_by_a_reload_takes_its_set_rule` ; **pas lancé**

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
