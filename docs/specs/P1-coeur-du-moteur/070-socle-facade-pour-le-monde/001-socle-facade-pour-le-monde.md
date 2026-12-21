# 070 — `facade-pour-le-monde`

- **Famille** : P1
- **État** : FUSIONNÉ le 2026-12-18
- **Ce que c'est** : points 1, 3 et 5 de core.md amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](../001-socle-du-moteur-et-reglages/amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md) : t3dd_ecs::commands::SET s'inscrit dans un hôte

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `facade-pour-le-monde` (créé par le conducteur le 2026-12-09, demandes de `004-monde-entites-et-composants` 44.1 d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `core.md` amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](../001-socle-du-moteur-et-reglages/amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md) point 6)
- **Contenu** : points 1, 3 et 5 de `core.md` amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](../001-socle-du-moteur-et-reglages/amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md) : `t3dd_ecs::commands::SET` s'inscrit dans un hôte à conducteur — **par la liste `t3dd_ecs::commands::inscribed_sets()`** (`004-monde-entites-et-composants` 75.7, écrite par `ecs-L10a`), qui donne aussi, quand le build a l'option `rollback`, `t3dd_ecs::rollback::commands::SET` (`world.rollback.status`, `world.rollback.photo.*`, le sujet `world.rolled_back`) ; si ce lot part avant la fusion d'`ecs-L10a`, il inscrit `commands::SET` seul et `ecs-L10a` remplace cet appel par la liste —, la façade remplit `CpuLevel::frame_workers`, la façade publie les déclarations des types du monde avec le registre des commandes ; page du manuel `docs/help/en/world/world-commands.md` (où vivent les commandes du monde, et d'où vient le regel), après `ecs-L8b` ; **ne tourne en même temps ni que `commandes-pour-le-monde` ni qu'`ecs-L8b-valeurs` (`004-monde-entites-et-composants` 76.1, validé point 4 : la page, et `tests/world_facade.rs`) : le second part de la page du premier fusionné** ; part après `ecs-L8b` (le premier temps : l'ensemble inscrit quel qu'en soit le contenu, et `frame_workers` ; `entity.move` y entre avec `ecs-L8b-valeurs`, qui repasse la parité C-8 et `world_commands_are_listed_with_a_conductor_only`), qui touche aussi `crates/t3dd_engine/src/boot/facts.rs`, jamais en même temps ; `frame-regel` part après ce lot
- **Fichiers possédés** : `crates/t3dd_engine/src/boot/mod.rs`, `crates/t3dd_engine/src/boot/facts.rs`, `crates/t3dd_engine/src/tasks/upkeep.rs`, `crates/t3dd_engine/src/run/world.rs`, `crates/t3dd_engine/src/run/start.rs`, `crates/t3dd_engine/src/run/mod.rs`, `crates/t3dd_engine/src/run/source.rs`, `crates/t3dd_engine/tests/world_facade.rs` (neuf)
- **Dépend de** : `ecs-L8b` (l'ensemble des commandes complet, le champ `frame_workers`) ; et, vérifiées par `git diff --name-only develop...<branche>` le 2026-12-09 : `doublons-9-en-jeu` et `doublons-9-fiabilite` (`src/run/start.rs`, `src/run/mod.rs`, `src/run/source.rs`, `src/tasks/upkeep.rs`), `doublons-10a` (`src/run/world.rs`, `src/run/mod.rs`, `src/run/source.rs`), `ecs-L7c` (`src/run/start.rs`, `src/run/mod.rs`)
- **Critère de fin** : —
- **Tests et bancs portés** : `world_commands_are_listed_with_a_conductor_only` ; l'étape `command-parity` (C-8) les voit sur les trois portes ; `the_published_declarations_freeze_into_the_types_of_the_main_world` ; `types_reload_finds_the_published_declarations` ; `cpu_levels_say_the_frame_workers_of_each_level` (`core.md` amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](../001-socle-du-moteur-et-reglages/amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md) point 3) ; **pas lancé**

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
