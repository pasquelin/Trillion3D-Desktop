# 059 — `ecs-vidage-sans-colonnes`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : le vidage de S5 ne reparcourt pas ce que les nœuds des magasins ont vidé : World::trim gag

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/034-lots-lignes-de-tableau-modules-ressources.md`

- **Id** : `ecs-vidage-sans-colonnes` (créé par le conducteur le 2026-12-08, relecture de `frame-vidage` ; `frame.md` amendement 37 point 10)
- **Contenu** : **le vidage de S5 ne reparcourt pas ce que les nœuds des magasins ont vidé** : `World::trim` gagne une portée (ou lit `trimmed_by_nodes`) qui laisse les magasins de colonnes déjà vidés par les nœuds du même lot de service, et S5 la demande ; le vidage des colonnes reste entier là où la mémoire ne revient jamais au système (les nœuds des magasins n'y tournent pas, `returns_to_system`) ; les docs périmées de `t3dd_ecs` qui parlent encore du nœud exclusif de la demande (`entity/world.rs:208`, `deferred/nodes.rs:410`) disent le drapeau que pose le conducteur (`frame.md` amendement 37 point 1) ; `ecs.md` amendement 31 point 19 renvoie à `frame.md` amendement 37 point 3 (la demande posée et baissée par le conducteur)
- **Fichiers possédés** : `crates/t3dd_ecs/src/entity/world.rs` et ses essais ; `crates/t3dd_ecs/src/deferred/nodes.rs` (doc) ; l'appel de S5 dans `crates/t3dd_frame` ; amendement d'`ecs.md` au besoin ; `docs/design/ecs.md` (le renvoi)
- **Dépend de** : `ecs-L7c` fusionné ; `frame-vidage` fusionné
- **Critère de fin** : ses tests ; aucun magasin parcouru deux fois par un vidage ; `tools/check.sh`
- **Tests et bancs portés** : un essai compte les magasins parcourus par un vidage demandé à S5

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
