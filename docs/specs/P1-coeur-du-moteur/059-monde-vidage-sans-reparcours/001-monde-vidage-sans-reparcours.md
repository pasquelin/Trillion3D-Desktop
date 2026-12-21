# 059 — `ecs-vidage-sans-colonnes`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : le vidage de S5 ne reparcourt pas ce que les nœuds des magasins ont vidé : World::trim gag

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ecs-vidage-sans-colonnes` (créé par le conducteur le 2026-12-08, relecture de `frame-vidage` ; `002-boucle-d-image/004-point-de-service-et-publication.md` A37.10)
- **Contenu** : **le vidage de S5 ne reparcourt pas ce que les nœuds des magasins ont vidé** : `World::trim` gagne une portée (ou lit `trimmed_by_nodes`) qui laisse les magasins de colonnes déjà vidés par les nœuds du même lot de service, et S5 la demande ; le vidage des colonnes reste entier là où la mémoire ne revient jamais au système (les nœuds des magasins n'y tournent pas, `returns_to_system`) ; les docs périmées de `t3dd_ecs` qui parlent encore du nœud exclusif de la demande (`entity/world.rs:208`, `deferred/nodes.rs:410`) disent le drapeau que pose le conducteur (`002-boucle-d-image/004-point-de-service-et-publication.md` A37.1) ; `004-monde-entites-et-composants` 31.19 renvoie à `002-boucle-d-image/004-point-de-service-et-publication.md` A37.3 (la demande posée et baissée par le conducteur)
- **Fichiers possédés** : `crates/t3dd_ecs/src/entity/world.rs` et ses essais ; `crates/t3dd_ecs/src/deferred/nodes.rs` (doc) ; l'appel de S5 dans `crates/t3dd_frame` ; `crates/t3dd_ecs/src/storage/mod.rs` (`ColumnTrim`, le paramètre de `Change::trim`, le compteur des essais) ; `crates/t3dd_ecs/src/test_support.rs` ; `crates/t3dd_ecs/tests/l5_world/graph.rs` ; `crates/t3dd_frame/tests/trim_at_service.rs` ; `docs/help/en/frame/frame.md` ; `docs/help/en/world/deferred-changes.md` ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md` (le renvoi du point 31.19)
- **Dépend de** : `ecs-L7c` fusionné ; `frame-vidage` fusionné
- **Critère de fin** : ses tests ; aucun magasin parcouru deux fois par un vidage ; `tools/check.sh`
- **Tests et bancs portés** : un essai compte les magasins parcourus par un vidage demandé à S5

## Rapport

`rapport.md`, dans ce dossier.
