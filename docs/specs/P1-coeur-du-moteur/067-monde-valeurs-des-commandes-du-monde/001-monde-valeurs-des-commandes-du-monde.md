# 067 — `ecs-L8b-valeurs`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : le point 1 de `004-monde-entites-et-composants` 52.1 (les valeurs des commandes du monde en ValueText : enti

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ecs-L8b-valeurs` (second temps d'`ecs-L8b`, `004-monde-entites-et-composants` 76.1, validé point 2)
- **Contenu** : le point 1 de `004-monde-entites-et-composants` 52.1 (les valeurs des commandes du monde en `ValueText` : `entity.create`, `entity.get`, `component.get`, `component.set`, `component.add` qui remplace et le dit, `component.remove`, `world.event.read`, `world.event.add`, `world.resource.get`, `world.resource.set`, la charge d'un lien, la valeur de départ de `component.describe`) et son point 6 (b) et (c) (`entity.move`, le résultat qui dit tous les handles neufs, le sujet `entity.moved`, `LendRefusal::PairRunning` changé en `EcsError::PairRunning`) ; le point 7 reste au premier lot de ce design qui part après `commandes-destruction-annulable` ; toute la part d'`ecs-L8b` de la page du manuel `docs/help/en/world/world-commands.md` (l'état du monde sur une part, les sujets de structure, la règle des liens par type, le regel dans un hôte qui tourne, les valeurs, le passage d'un monde à l'autre) ; repasse la parité C-8 et l'essai `world_commands_are_listed_with_a_conductor_only` de `facade-pour-le-monde`
- **Fichiers possédés** : `crates/t3dd_ecs/src/commands/**`, `crates/t3dd_ecs/src/deferred/extract.rs`, `crates/t3dd_ecs/src/deferred/batch.rs`, `crates/t3dd_ecs/src/entity/world.rs`, `crates/t3dd_ecs/src/event/mod.rs`, `crates/t3dd_ecs/tests/l8_commands.rs` et `crates/t3dd_ecs/tests/l8_commands/`, `docs/help/en/world/world-commands.md` ; par exception, seulement si `facade-pour-le-monde` est fusionné avant lui et que son essai nomme les commandes une à une, `crates/t3dd_engine/tests/world_facade.rs`
- **Dépend de** : `commandes-pour-le-monde`, `ecs-L8b` ; il ne tourne en même temps ni qu'`ecs-L10a` (`src/commands/mod.rs`, `src/entity/world.rs`, la page), ni qu'`ecs-L10b` (`src/event/**`), ni que `facade-pour-le-monde` (la page, `crates/t3dd_engine/tests/world_facade.rs`) ; il ouvre `frame-mondes-pretes` (`entity.move`)
- **Critère de fin** : C-8
- **Tests et bancs portés** : `entity_move_round_trips_between_two_tracks` ; `entity_move_gives_every_new_handle` ; `entity_move_refused_in_a_running_pair` ; `entity_move_copy_keeps_the_source` ; les essais d'`ecs-L8` qui lisent et écrivent une valeur par les commandes, repris par des objets ; `world_commands_are_listed_with_a_conductor_only` repassé ; **pas lancé**

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
