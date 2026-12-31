# 249 — `ecs-L10b`

- **Famille** : P1
- **État** : FAIT (fusionné le 2026-12-24)
- **Ce que c'est** : d'abord ecs-L10b et ecs-L8c ensemble ; puis frame-L9, ecs-L10c et ecs-L8b-valeurs ensemble

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Vague** : V21
- **Lots (≤ 5)** : d'abord `ecs-L10b` et `ecs-L8c` ensemble ; puis `frame-L9`, `ecs-L10c` et `ecs-L8b-valeurs` ensemble ; `ecs-L9`, `frame-L8`
- **Ce qui la débloque** : `ecs-L10b` après `ecs-L10a` (`src/deferred/plan.rs` commun) ; `ecs-L8c` après `ecs-L8b` ; `frame-L9` après `ecs-L10a`, `ecs-L10b` et `ecs-L8c` ; `ecs-L10c` après `ecs-L10b` et `ecs-L8b` ; `ecs-L8b-valeurs` après `commandes-pour-le-monde`, `ecs-L10a` et `ecs-L10b` (`src/event/**`), jamais avec `facade-pour-le-monde` (la page, `crates/t3dd_engine/tests/world_facade.rs`) ; `frame-L7`, `ecs-L8`
- **Remarque** : `ecs-L10b` (la crate) et `ecs-L8c` (l'exemple) n'ont aucun fichier commun, ni `ecs-L10c`, `frame-L9` et `ecs-L8b-valeurs` (pages du manuel comprises : `ecs-L8b-valeurs` vit dans `src/commands/**`, `src/deferred/extract.rs`, `src/deferred/batch.rs`, `src/entity/world.rs`, `src/event/mod.rs` et `world/world-commands.md`) ; **DEC-235** : `ecs-L9` (C-4) et `frame-L8` (C-5), les deux bancs que la porte exige, écrits ici et mesurés en une série de nuit avant le rapport

## Rapport

Lot `ecs-L10b`, branche `lot/monde-retour-en-arriere-2`. Cette fiche couvre `ecs-L10b` seul : les autres lots cités ont leur propre fiche.

**Résultat.** Un retour en arrière du monde défait les naissances et les morts d'un système prédit. Un événement de présentation garde la même clé quand un pas est rejoué.

| Point de la spec du monde | Ce que fait le code |
|---|---|
| 24.28, 82.23 | clé d'un événement de présentation : source, type, pas de la piste, rang (`src/event/presentation.rs`) |
| 24.36, 24.39 (a), 82.11 (a), 82.24 | chaque changement est jugé contre `touches` et `destroys_with`, puis refusé, compté et écrit au journal (`src/deferred/reach.rs`) |
| 82.11 (b) | la portée `all` suit les entités nées d'un système prédit (`src/rollback/born.rs`) |
| 82.11 (c) | un lot `World` hors de `touches` est refusé entier (`ecs.batch_outside_touches`) |
| 24.42 | deux systèmes de même nom sont refusés (`ecs.system_name_taken`) ; manuel à jour |

**Relecture complète** : deux tours, quatre défauts corrigés (clé d'un événement rangé entre deux pas, liens d'une entité détruite, changements en attente jugés par une autre déclaration, lot annulé refusé à tort). L'agent qui conduit a relu les dernières corrections.

**Essais** : chaque essai neuf a été vu rouge sur sa faute. 300 pas avec la fenêtre ouverte : zéro allocation après le pas 100.

**Pas mesuré** : le coût du contrôle des destructions. Aucun banc ne le donne.

**Reste** : la règle de la portée `all` n'est pas appelée par le moteur (demande 295, défaut d'avant ce lot).
