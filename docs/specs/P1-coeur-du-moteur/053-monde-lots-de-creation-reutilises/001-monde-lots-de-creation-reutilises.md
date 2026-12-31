# 053 — `ecs-lots-de-creation-reutilises`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un lot de création se réemploie sans allouer : un CreationBatch n'a aujourd'hui ni clear n

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ecs-lots-de-creation-reutilises` (créé par le conducteur le 2026-12-10, relecture d'`ecs-archetypes-directs`)
- **Contenu** : **un lot de création se réemploie sans allouer** : un `CreationBatch` n'a aujourd'hui ni `clear` ni réemploi ; un jeu qui crée un lot à chaque image (projectiles, particules) alloue à chaque image ses listes au remplissage (`sections`, `columns`, `spans`…) et, à l'application, `covered` (`Vec<BitSet>`, `deferred/batch.rs:643`), `at`, `origin`, `handles`, `placing` ; un `CreationBatch::clear` qui garde sa place, les ensembles `covered` gardés par le monde ; un amendement d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` à son départ ; DEC-080
- **Fichiers possédés** : à fixer à son départ par amendement (`src/deferred/batch.rs`, `src/entity/world.rs`, ses essais)
- **Dépend de** : `ecs-archetypes-directs` fusionné (fait) ; après `ecs-L8b` s'ils se croisent
- **Critère de fin** : ses tests ; `tools/check.sh`
- **Tests et bancs portés** : un lot réemployé à chaque image n'alloue rien en régime établi ; **fusionné le 2026-12-10** : `004-monde-entites-et-composants` 56.1 (validé par le conducteur ; fichiers hors ligne acceptés : `tests/arrival_at_once.rs`, `src/registry/detached.rs`, `src/held.rs`, `src/deferred/plan.rs`), trois tours de relecture complète, conformité finale et ses retouches ; `tools/check.sh` passé sauf un essai de temps de `xtask` sous charge, vert seul

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
