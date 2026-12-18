# 249 — `ecs-L10b`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : d'abord ecs-L10b et ecs-L8c ensemble ; puis frame-L9, ecs-L10c et ecs-L8b-valeurs ensemble

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Vague** : V21
- **Lots (≤ 5)** : d'abord `ecs-L10b` et `ecs-L8c` ensemble ; puis `frame-L9`, `ecs-L10c` et `ecs-L8b-valeurs` ensemble ; `ecs-L9`, `frame-L8`
- **Ce qui la débloque** : `ecs-L10b` après `ecs-L10a` (`src/deferred/plan.rs` commun) ; `ecs-L8c` après `ecs-L8b` ; `frame-L9` après `ecs-L10a`, `ecs-L10b` et `ecs-L8c` ; `ecs-L10c` après `ecs-L10b` et `ecs-L8b` ; `ecs-L8b-valeurs` après `commandes-pour-le-monde`, `ecs-L10a` et `ecs-L10b` (`src/event/**`), jamais avec `facade-pour-le-monde` (la page, `crates/t3dd_engine/tests/world_facade.rs`) ; `frame-L7`, `ecs-L8`
- **Remarque** : `ecs-L10b` (la crate) et `ecs-L8c` (l'exemple) n'ont aucun fichier commun, ni `ecs-L10c`, `frame-L9` et `ecs-L8b-valeurs` (pages du manuel comprises : `ecs-L8b-valeurs` vit dans `src/commands/**`, `src/deferred/extract.rs`, `src/deferred/batch.rs`, `src/entity/world.rs`, `src/event/mod.rs` et `world/world-commands.md`) ; **DEC-235** : `ecs-L9` (C-4) et `frame-L8` (C-5), les deux bancs que la porte exige, écrits ici et mesurés en une série de nuit avant le rapport

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
