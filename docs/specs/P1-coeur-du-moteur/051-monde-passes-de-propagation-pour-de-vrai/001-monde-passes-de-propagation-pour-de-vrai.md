# 051 — `ecs-L7d`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : ce qu'ecs-L7c laisse, avec un porteur : les passes s'allument pour de vrai : le champ Syst

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ecs-L7d` (créé par le conducteur le 2026-12-08, conformité finale d'`ecs-L7c` ; `004-monde-entites-et-composants` 46.1, 46.2 et 46.4)
- **Contenu** : **ce qu'`ecs-L7c` laisse, avec un porteur** : les passes s'allument pour de vrai : le champ `SystemSetup::passes`, `NeedBuild::passes()`, le repli « une passe » du gabarit de `t3dd_frame` levé, `spatial.propagate` déclaré `passes = "ecs.spatial.depth_passes"` (`004-monde-entites-et-composants` 27.1 (b) et 2) ; `World::remove_all_now` : une entité qui quitte un arbre en sort en un seul déplacement (`004-monde-entites-et-composants` 31.12) ; une commande qui lit l'état de la hiérarchie (`HierarchyStatus`), pilotable par terminal, MCP et UTCP ; aucun nombre en dur
- **Fichiers possédés** : à fixer à son départ par amendement (`src/stage/decl.rs`, `src/stage/need.rs`, `src/spatial/**`, `src/entity/world.rs`, un fichier de `t3dd_frame` pour le gabarit, `tests/l7d_*.rs`, `docs/help/en/world/placement.md`)
- **Dépend de** : `ecs-L7c` fusionné ; `facade-fil-principal` fusionné (fait, `141257d14` : il n'inscrit pas `EcsSpatialSettings` ; ce lot le fait, dans `crates/t3dd_engine/src/settings/`, et fait lire à `pass_counts` (`crates/t3dd_engine/src/run/start.rs`) les systèmes du socle, `004-monde-entites-et-composants` 46.2)
- **Critère de fin** : ses tests ; aucune allocation en régime établi ; `tools/check.sh`
- **Tests et bancs portés** : `propagation_same_on_any_count_of_workers` avec les passes allumées ; un essai d'une sortie d'arbre en un déplacement ; l'essai de la commande d'état ; **fusionné le 2026-12-10** : `004-monde-entites-et-composants` 53.1 (validé par le conducteur ; fichier hors ligne accepté : `t3dd_module/src/host/serve.rs`), trois tours de relecture complète, conformité finale et ses retouches, `tools/check.sh` passé en entier ; restent portés ailleurs : `ecs-archetypes-directs`, `reglages-graphe-de-pas`, la mesure des huit nœuds (conducteur, au calme, avant la porte)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
