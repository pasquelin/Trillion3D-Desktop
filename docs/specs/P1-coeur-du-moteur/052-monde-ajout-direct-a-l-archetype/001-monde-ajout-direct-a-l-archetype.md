# 052 — `ecs-archetypes-directs`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : l'ajout de plusieurs types va droit à l'archétype d'arrivée : insert_all_now, AddValues, l

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ecs-archetypes-directs` (créé par le conducteur le 2026-12-10, relecture d'`ecs-L7d` ; `004-monde-entites-et-composants` 53.5)
- **Contenu** : **l'ajout de plusieurs types va droit à l'archétype d'arrivée** : `insert_all_now`, `AddValues`, la création d'une entité à plusieurs types et les lots de création (`deferred/batch.rs`, `deferred/plan.rs`) pas à pas aujourd'hui, un archétype intermédiaire vide par type, compté dans la limite des archétypes ; même méthode que `ArchetypeGraph::step_removing` (une arête gardée par ensemble, sinon `by_keys`) ; un amendement d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` à son départ ; aucune allocation en régime établi
- **Fichiers possédés** : à fixer à son départ par amendement (`src/registry/archetype.rs`, `src/entity/world.rs`, `src/deferred/batch.rs`, `src/deferred/plan.rs`, ses essais)
- **Dépend de** : `ecs-L7d` fusionné (fait) ; après `ecs-L8b` s'ils se croisent sur `entity/world.rs`
- **Critère de fin** : ses tests ; `tools/check.sh`
- **Tests et bancs portés** : un ajout de trois types ne fait qu'un archétype ; refait, il n'en fait aucun ; aucune allocation ; **fusionné le 2026-12-10** : `004-monde-entites-et-composants` 54.1 (validé par le conducteur ; fichier hors ligne accepté : `tests/l6b_world/classes.rs`), trois tours de relecture complète, conformité finale et ses retouches, `tools/check.sh` passé en entier ; `ecs-L8b` reprend `develop` (fichiers partagés : `entity/world.rs`, `deferred/plan.rs`, `deferred/batch.rs`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
